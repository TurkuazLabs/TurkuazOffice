<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/pdf-ingress-foundation.md
Amac: Bagimsiz PDF modulunun ilk girdi kontratini kaydeder
Modul - FileType: Documentation - Markdown
Version: 0.5.0
Aciklama: Bounded reader ve strict envelope preflight; parser/renderer kabul siniri
Bagimli Oldugu Katman: Documentation -> Service -> Model
-->

# PDF ingress foundation

Durum: Ilk envelope preflight 1eb1f18 icin dogrulandi. ADR 0022, PR #85'tedir. Klasik xref okuma dilimi yeni CI bekliyor.

GOAL: Writer export adapterini degistirmeden PDF okuma icin ayri
workspace crate ve guvenli ilk girdi siniri. Kanonik giris:
turkuaz-office-pdf::read_pdf_envelope(Read). UI veya dosya association
aktif edilmez. Yeni harici dependency yok.

Strict preflight:
- 32 MiB girdi siniri, en fazla limit + 1 byte okunur.
- Offset 0'da PDF 1.0-1.7 veya 2.0 header; CR/LF/CRLF.
- Son 1024 byte icinde final startxref, decimal byte offset ve
  EOF marker. Offset header sonrasinda, final trailer oncesinde.
- Hatali IO, boyut, version, footer ve offset typed hata.
- Byte'lar degistirilmez. Envelope API klasik xref veya stream yapisinin
  icerigini dogrulamaz; onarim veya guess yoktur.
- PDF header, catalog tarafindan override edilebilir; bu API
  yalniz header versiyonunu raporlar.

ACCEPTANCE: public API unit/integration, fmt/check/clippy ve tam
workspace CI. Kaynak: PDF Association ISO 32000-2:2020 clause 7
errata https://pdf-issues.pdfa.org/32000-2-2020/clause07.html .

BLOCKERS: Bu API gecerli PDF, guvenli PDF veya render izni vermez.
Parser dependency/lisans/advisory audit, encrypted file policy,
object/xref graph, stream expansion budget, CPU/time limit,
sandboxed rendering, page count, metadata, real PDF fixtures
ve Windows/Linux native kabul sonraki zorunlu asamalardir.
Read implementasyonu blocking olabilir; ingress byte limit bir
timeout veya mutlak memory budget degildir. Strict profile bazi
tolerant reader'larin kabul ettigi dosyalari reddedebilir.
Writer PDF export ve Desktop composition degismedi.

## P-PDF.02 - Bounded classic xref inspection

10 Aralik 2026 baseline: modules/pdf 1eb1f18, workspace 48485688112,
preview 48485688140, audit 48485688126 PASS. Windows ve Linux ayri
envelope_tests 8/8 PASS. PR #87 draft, develop hedefi korunur.

Yeni API read_classic_xref(&PdfEnvelope) yalniz final klasik xref
section icindeki fixed-width kayitlari okur. Kaynak ISO 32000-2:2020
7.5.4 ve 7.5.5 errata:
https://pdf-issues.pdfa.org/32000-2-2020/clause07.html

- 100000 kayit, 64 byte control-line/prefix limiti. Girdi envelope
  siniri 32 MiB korunur. Sparse object ID icin dense buffer yoktur.
- Subsection count/range, duplicate ID, generation, flag ve 20 byte
  entry bicimi checked arithmetic ile dogrulanir.
- In-use offset header sonrasinda ve xref section oncesinde olmalidir;
  free entry next-free ID olarak ayrilir. Obje icerigi okunmaz.
- Final startxref siniri disina cikilmaz; trailer dictionary prefix
  aranir ama dictionary ayrismaz. Onceki revision'lar takip edilmez.
- Xref stream typed unsupported; incremental/hybrid/encryption,
  trailer /Size ve /Root, free-chain, object identity/graph,
  decompression ve renderer validation henuz yoktur.
- Sonuc sadece bu section kayitlaridir, PDF validity, encryption-free
  guarantee veya render izni DEGILDIR. Tam ISO uyumlulugu iddia edilmez.

10 yeni public API testi: object offsets, EOL, sparse range, xref
stream, count overflow, entry budget, malformed records, offset range,
overlap ve trailer prefix. Yeni testler CI bekliyor. Yeni dependency,
workspace/lock degisikligi, IPC, UI, Writer veya diger modul degisikligi yok.

## P-PDF.03 - Classic xref compiler-backed acceptance

14 Aralik 2026, 9415d70: Linux Rust job 151661353491 ve Windows
Rust job 151661353748, classic_xref_tests 10/10 ve envelope_tests
8/8 PASS. Preview 49291929903 ve audit 49291930189 PASS.
Workspace 49291929879 FAIL: Rust quality job 151661353456 Format
adiminda sekiz rustfmt diff'i; check/clippy bu job'da calismadi.
Iki dosyaya CI'nin sekiz exact format hunk'i uygulandi. Davranis,
test sayisi, dependency, public API ve diger modul degismedi.
Yeni exact SHA quality CI bekleniyor; local Rust toolchain mevcut degil.

## P-PDF.04 - Indirect object header inspection

P-PDF.03 exact SHA 600460b: workspace 49295506913, preview
49295506851, audit 49295506925 all PASS. Windows job 151673708494
and Linux job 151673708707 each confirm 18/18 PDF tests; Rust quality
151673709048 passed.

New read_classic_object_headers(&PdfEnvelope) uses the existing
read_classic_xref entry point on the same immutable envelope. Only
in-use records are inspected. Each prefix is limited to 128 bytes
and cannot cross the final xref boundary. Exact unsigned object ID,
generation and obj token boundary are required; mismatches fail with
typed errors. The result contains locations and header ends sorted
by object number, not a parsed body or trusted object range.

Eight public API tests cover a synthetic one-page catalog/page-tree/
page/content-stream fixture, generation/whitespace, free records,
identity mismatches, malformed tokens and offsets, prefix budget,
aliases, and propagated xref errors. The one-page fixture is not
rendered and does not prove page-tree parsing. Comments between header
tokens are outside this strict initial profile. Previous xref sections,
compressed objects, trailer dictionary, encryption, object body/stream
parsing, page graph validation and sandboxed renderer remain open.
No dependency, workspace, IPC, Writer or Sheet changes. New tests and
quality gates require exact-SHA CI; local Rust toolchain unavailable.

## P-PDF.05 - Object header compiler-backed acceptance

14 Aralik 2026, 4847a5c: Windows Rust job 151786034653 ve Linux
Rust job 151786034622, object_header_tests 8/8, classic_xref_tests
10/10, envelope_tests 8/8 PASS. Preview 49327145167 ve audit
49327145593 PASS. Workspace 49327145196 FAIL: Rust quality job
151786034803 Format adiminda dort rustfmt diff'i; bu job'in sonraki
check/clippy adimlari calismadi. Iki dosyada dort exact CI format
hunk'i uygulandi. Davranis, public API ve test sayisi degismedi.
Yeni exact SHA CI bekleniyor. Yerel Rust toolchain yok; belge body,
trailer dictionary, page tree, encryption ve renderer henuz acik.

## P-PDF.06 - Bounded direct values and classic trailer

P-PDF.05 SHA 4b5765a: Rust quality 151823580326 PASS, Linux Rust
151823581015 PASS, audit 49337594996 PASS; workspace 49337594634 and
preview 49337594606 were still running when this slice began.

New read_classic_trailer(&PdfEnvelope) reuses read_classic_xref and
reads the final trailer dictionary without scanning object bodies.
The private direct-value service supports dictionaries, arrays,
integer, boolean, null, byte names, hex strings and unresolved
indirect references. PDF name #xx decoding precedes duplicate-key
and policy checks. Literal strings and real numbers are not yet
supported. Maximum input is 64 KiB, maximum value depth 16 and
maximum value nodes 4096. These are conservative product limits.

Strict classic trailer policy rejects /Encrypt, /Prev and /XRefStm
(including escaped name spellings), requires direct integer /Size
matching highest indexed ID + 1, and requires /Root to reference
an in-use xref record with the exact generation. No resolution of
the catalog, encryption detection beyond this trailer, prior revision
traversal, stream parsing or render authorization. Unknown supported
syntax is inert data only. ISO reference: PDF Association clause 7.3
and 7.5.5 errata https://pdf-issues.pdfa.org/32000-2-2020/clause07.html .

Eight new integration tests cover nested syntax, comments, escaped
keys, duplicate rejection, policy keys, size/root, unsupported values,
and depth/node/byte budgets. New source remains candidate until the
current baseline CI completes. No external dependencies, IPC, desktop,
Writer, Sheet, Cargo workspace or lock changes. Local Rust toolchain
unavailable; exact candidate compilation and formatting are NOT RUN.

## P-PDF.07 - Trailer compiler-backed acceptance

14 Aralik 2026: e17a8a5 aktif PR #87. Windows Rust job 151876544686
ve Linux Rust job 151876544915 PASS; classic_trailer_tests 8/8 her
iki platformda dogrulandi. Preview 49352288538 ve audit 49352288354
PASS. Workspace 49352288283, Rust quality 151876544614 Format
adiminda sekiz rustfmt diff'i nedeniyle FAIL; check/clippy NOT RUN.
Uc dosyaya exact CI format hunk'lari uygulandi. Islevsel davranis,
public API, dependency ve diger moduller degismedi. Yeni SHA CI
bekleniyor. Katalog nesnesi ve sayfa agaci henuz okunmuyor.

## P-PDF.08 - Catalog and root page-tree inspection

P-PDF.07 SHA f3808d7: Rust quality and Ubuntu Rust tests passed;
audit 49366350318 PASS. Workspace 49366350292 and preview 49366350392
were still running at the start of this slice. Preserve the active
baseline until the complete CI outcome is known.

New read_classic_catalog(&PdfEnvelope) builds one classic xref table,
checks the existing strict trailer policy and matches in-use object
headers from the same envelope. Resolve /Root and /Pages by exact
ID and generation; require /Type /Catalog and /Type /Pages, no root
/Parent, bounded nonnegative integer /Count and an array of unique
in-use /Kids references. A repeated direct child, self reference or
catalog reference is rejected. Count remains declared metadata, not
an independently traversed page count.

Dictionary object reads reuse the existing direct-value parser and
require the exact endobj token with only whitespace/comments until
the next indexed object or xref boundary. Each selected object span
is limited to 64 KiB. No body search, stream decoding, repair or
recursive graph traversal. Xref/header matching and these boundaries
do not prove offsets are outside another object's stream. Strict
profile can reject otherwise readable PDFs. Literal strings, real
numbers, complete tree traversal, inherited page dimensions, graph
validation and renderer authorization remain unsupported.

Eight public API tests: root metadata, declared vs observed count,
catalog type, root identity/type, child references/count, exact
endobj/stream rejection, span limit and encrypted trailer policy.
No dependency, lockfile, desktop composition or other module changes.
Candidate tests and format verification NOT RUN locally; Rust toolchain
unavailable. No merge or release.

## P-PDF.09 - Bounded full classic page-tree traversal

P-PDF.07 f3808d7 exact workspace 49366350292, preview 49366350392
and audit 49366350318 PASS. P-PDF.08 5425142 advanced to modules/pdf
with a non-force expected-head update. Its own CI is not yet verified.

GOAL: verify actual page references and counts, preserving Kids order.
New read_classic_page_tree(&PdfEnvelope) shares catalog resolution and
a sorted physical offset index with the existing catalog API.
Validate every Pages node's Count against the actual leaf count and
each child's exact Parent ID/generation. Reject repeated nodes, cycles,
shared descendants, wrong types, malformed Kids and invalid references.
Depth is bounded to 64 edges; node count is bounded by the classic
xref limit. No allocation from declared Count. The result is metadata,
not validated content, geometry or permission to render. The sorted
offset index avoids scanning all headers for each dictionary lookup.

ACCEPTANCE: eight additional synthetic public API tests for nested
order, empty root, root/subtree counts, cycles/shared descendants,
parent/type, child/count syntax, unresolved references and depth.
Local compilation, fmt and clippy NOT RUN (no Rust toolchain).
BLOCKERS: literal strings and real numbers, inherited MediaBox/CropBox,
Rotate, content streams, stream ownership, broader PDF profiles and
renderer sandbox remain open. No dependency, lockfile, desktop or
other module change. Candidate only; no merge, release or tag.

## P-PDF.10 - Direct page geometry and inherited attributes

P-PDF.08 5425142: audit 49369453674 PASS. Rust quality job
151938005814 failed at Format (three rustfmt hunks in catalog.rs
and lib.rs); remaining workspace jobs were running at inspection.
Exact known catalog formatting fixes and corresponding lib import
formatting were incorporated in this candidate. P-PDF.09 is not
compiler-verified and the active branch is unchanged.

GOAL: resolve direct MediaBox, CropBox and Rotate by nearest ancestor
or leaf. The same bounded tree traversal serves read_classic_page_tree
and read_classic_page_layout. Geometry validation is opt-in and tree
metadata remains independently available. Null is treated as absent
for geometry attributes. Normalize rectangle endpoints, intersect crop
with media, default crop to effective media and rotate to zero.
Normalize integer multiples of 90, and apply page-local UserUnit
(default 1) to visible dimensions in PDF points. The model exposes
effective clipped crop, media and rotated width/height. Decimal
tokens are preserved as validated strings in PdfValue::Real, no
exponents or special float values, then converted to bounded f64
for geometry. Strict product limits: 64-byte real token, absolute
coordinates <= 1e9, positive UserUnit <= 75000. Precision is f64,
not an exact rational geometry engine.

ACCEPTANCE: nine new integration tests (decimal tokens and eight
layout tests), including defaults, nested inheritance, sibling
isolation, null, reversed corners, clipping, rotation and unit,
invalid boxes/scale, and tree/count regression. Existing unsupported
real test updated to reject malformed/exponential tokens. Local
fmt/check/clippy and all new tests NOT RUN (toolchain unavailable).
BLOCKERS: indirect geometry values, literal strings, compressed
objects, incremental/encrypted profiles, content/resource resolution
and sandboxed rendering. No dependency or other module changes.
No merge/release. Candidate is separate from active CI.

## P-PDF.11 - Bounded raw page contents

GOAL: read the raw Contents of one zero-based page without copying,
decoding or interpreting binary payloads. read_classic_page_contents
reuses the same validated tree traversal and object index. Missing
or null Contents is empty; direct reference and direct arrays of
references are supported. Indirect array objects are not supported.
Preserve order and repetitions. Resolve direct integer Length or
one exact-generation integer object, never search for endstream.
Require LF/CRLF after stream, a separate EOL before endstream,
exact endstream/endobj tokens and no trailing non-comment data.
The next indexed offset bounds the object; stream ownership across
the entire document is still unproven. Strict profile may reject
otherwise readable PDFs. Filter name or array is inert metadata;
no decoding, no external file access (F, FFilter, FDecodeParms
rejected). DecodeParms remains unprocessed. Borrowed payloads have
8 MiB per stream, 16 MiB aggregate per page and 4096 references as
upper bounds; the direct value node budget may be stricter.
ACCEPTANCE: nine synthetic public tests for binary payload,
indirect Length, filters, order, empty pages, invalid references,
length/boundaries and resource limits. Existing candidate geometry
and page tree tests remain NOT RUN until exact SHA CI. No local
Rust toolchain. No dependencies, lockfile or other module changes.
BLOCKERS: compressed stream decoding, indirect Contents array,
literal strings, resources, graphics operators, global stream
ownership, real PDF fixtures and renderer sandbox. No merge/release.

Security follow-up: aggregate parsed stream dictionary prefixes are
limited to 2 MiB per selected page, including repeated zero-length
streams. A tenth negative test covers metadata amplification.

## P-PDF.12 - Bounded elementary stream filters

GOAL: decode raw selected-page contents using the existing validated
stream API, in original stream and filter order. New service
decode_classic_page_contents supports ASCIIHexDecode, ASCII85Decode
and RunLengthDecode, without dependencies or lock changes. Strict
end markers and malformed/trailing data errors; ASCIIHex odd nibble,
ASCII85 zero and partial groups, RunLength literal/repeat packets.
Only parameter-free filters (absent/null DecodeParms, or aligned
null array) are accepted. No silent fallback for unsupported filters.
Per-stage decoded output and aggregate final page output <= 16 MiB,
at most eight filters per stream and 64 MiB aggregate byte work
(input/output charged across stages). These are product budgets,
not wall-clock or precise allocator memory bounds.

ACCEPTANCE: eight new public synthetic tests for known vectors,
filter chains and ordering, malformed data, unsupported filters
and params, expansion limits, and raw error propagation.
BLOCKERS: FlateDecode, LZWDecode, predictors, literal strings,
graphics instruction parser, real-document acceptance and sandbox.
Candidate compilation, fmt, clippy and new tests NOT RUN locally.
No release or merge. Prior exact SHA 5425142 Windows/Linux tests
PASS; workspace format FAIL, known hunks corrected in candidates.

## P-PDF.13 - Bounded FlateDecode

GOAL: decode PDF zlib/DEFLATE content in the existing ordered filter
pipeline. Use exact flate2 1.1.11 with the explicit miniz_oxide
feature instead of a new home-grown DEFLATE implementation.
Upstream package and feature documentation:
https://docs.rs/crate/flate2/1.1.11
https://docs.rs/crate/flate2/1.1.11/features
The upstream flate2 license is MIT OR Apache-2.0. One new direct
dependency in this crate; resolved workspace dependencies and backend
feature unification, transitive licenses, SCA and SBOM require CI
evidence. Cargo.lock was not available at the inspected ref; do not
fabricate one or claim resolved dependency reproducibility.

Use an 8 KiB scratch buffer, exact zlib end status, backend checksum
verification, progress checks and rejection of trailing or concatenated
data. Raw DEFLATE/GZIP and preset-dictionary streams are unsupported.
Existing 16 MiB stage/page and 64 MiB work budgets remain in force.
Predictor parameters are explicitly rejected, not silently ignored.

ACCEPTANCE: seven additional tests for independent Python zlib vectors,
filter chains, checksum/truncation/wrapper rejection, trailing data,
unsupported predictor, expansion and multi-chunk decoding.
The independent fixture bytes were generated locally with Python;
Rust compilation, fmt, clippy, Rust tests and dependency audit NOT RUN.
BLOCKERS: LZW, predictors, broader object syntax, graphics commands,
real PDF fixtures, and sandboxed rendering. No merge or release.

## P-PDF.15 - Bounded LZWDecode

GOAL: add MSB-first LZW 9-12 bit decoding, clear/EOD codes,
EarlyChange 0/1 (default 1), dictionary growth and special next-code
expansion. Fixed 4096-entry prefix/suffix tables and 4096-byte
scratch, no per-entry string allocation. Reuse existing decoded
output/work limits and ordered filter stages. Strict first clear,
explicit EOD, zero final padding and no trailing bytes. At table
capacity, continue reading valid codes until clear/EOD.
DecodeParms now validates LZW EarlyChange only, accepts direct
dictionary for a single named filter or aligned array for a filter
array; unknown/indirect parameters fail closed. TIFF/PNG predictors
remain unsupported. No new dependency or lockfile edits.

ACCEPTANCE: six synthetic tests for literals, special case, reset,
both width schedules through 12 bits and table saturation, filter
chain, invalid codes/padding/parameters and bounded expansion.
Prior exact SHA 7ea715f: Windows/Linux Rust tests PASS (84 PDF
tests each), format FAIL. Exact rustfmt hunks applied in 236c780,
whose CI is in progress at candidate preparation. Local compilation,
fmt, clippy and new Rust tests NOT RUN. No merge/release.

CI follow-up: workspace run 49374476145 on 236c780 passed Format,
but Clippy job 151955889201 failed on two useless_vec diagnostics in
classic_contents_tests.rs. Replaced both temporary vectors with array
repeat, without weakening lints or changing test inputs. Also aligned
new LZW imports/test formatting by inspection; exact fmt and clippy
on the new SHA are not yet verified. No changes outside PDF scope.

## P-PDF.16 - TIFF horizontal predictor

GOAL: implement Predictor 2 after Flate/LZW decompression, plus
explicit Predictor 1 identity. DecodeParms validates Colors,
BitsPerComponent, Columns and Predictor (plus LZW EarlyChange).
Support 1, 2, 4, 8 and 16-bit samples, component-stride horizontal
addition modulo sample width, independent rows and big-endian
16-bit samples. Preserve unused packed-row padding. Checked
dimensions, strict 1 MiB row limit, reject partial rows and unknown
parameters. In-place reconstruction with precharged sample work
against the existing aggregate budget. No new dependencies.
PNG predictors 10-15 remain unsupported.
ACCEPTANCE: seven synthetic public tests for row reset, wrapping,
interleaved components, packed samples, 16-bit samples, LZW
integration, invalid parameters/partial rows and identity.
Prior 5708cb4 CI in progress; candidate not locally compiled,
formatted or tested. No merge or release.

## P-PDF.17 - PNG row predictors

GOAL: support Predictor 10-15 in the existing Flate/LZW pipeline.
Use each row's mandatory tag (0 None, 1 Sub, 2 Up, 3 Average,
4 Paeth) for reconstruction, including fixed predictor modes.
Byte stride is ceil(Colors * BitsPerComponent / 8), independent
of packed sample arithmetic used by TIFF. Use wrapping byte
addition, zero neighbors at edges, floor average and deterministic
Paeth tie order. Compact tag bytes forward in the original buffer;
no second output or previous-row allocation. Keep existing 1 MiB
row cap, stage/page budgets and precharge the tagged input bytes
for predictor work. Reject partial rows, unknown tags and invalid
parameters. No dependency additions.
ACCEPTANCE: six synthetic tests (all tags and parameter modes,
wraparound, packed/multicomponent/16-bit stride, LZW integration,
invalid tags/truncation, empty/multirow input).
Local Rust compile/fmt/clippy/tests NOT RUN. Candidate follows
P-PDF.16, whose exact-SHA CI is not yet available. No merge/release.

## P-PDF.18 - Restricted content instruction syntax

GOAL: parse decoded content as inert operator/operand records with
source stream reference and decoded operator byte offset. Reuse
direct syntax with content-only literal strings (nested parentheses,
escape/octal/EOL handling), disable indirect references in content.
Allow-list common graphics, text, path, color and resource-name
operators; check operand shape and count. No operator execution,
graphics state, font interpretation, resource access or rendering.
Unknown operators, inline images, cross-stream operand fragments
and malformed values fail closed. Existing dictionary API remains
strict and does not enable literal strings. Page limits: 100000
instructions, 200000 operand nodes, 64 operands per instruction,
64 KiB per operand; existing decoded page/depth/node caps apply.
ACCEPTANCE: seven synthetic tests for offsets, ordered streams,
strings and arrays, bad operators/shapes, malformed/cross-stream
operands, count limits and empty pages. Local compile/fmt/clippy/tests
NOT RUN; previous LZW CI still in progress. No merge/release.

## P-PDF.19 - Restricted graphics-state engine

GOAL: evaluate q/Q, cm, w/J/j/M/d and device gray/RGB/CMYK
color state commands. Explicit default state, affine composition,
64 saved states, 64 dash entries, finite numeric and matrix
coefficient bounds of 1e9. Save/restore all implemented fields
across ordered content streams. Reject invalid line/dash values,
underflow, overflow and unbalanced stack. Clip device color
components to [0,1], without color space conversion.

The first API is deliberately state-only: identity initial matrix
in default user space, no device/page transform, clipping, text,
path construction, rendering or resource execution. Other commands
fail closed rather than silently producing incomplete state.
The internal StateMachine is separated for subsequent vector
path integration. No dependency changes.

ACCEPTANCE: seven new synthetic tests of defaults, noncommuting
matrix order, cross-stream full-state restore, color clipping,
invalid numbers/dashes, stack limits and unsupported instructions.
Previous exact SHA 5708cb4 Windows/Linux 90 PDF tests each PASS.
P-PDF.18 CI is in progress. Local compile/fmt/clippy/new tests
NOT RUN. No merge/release.

## P-PDF.20 - Vector path paint records

GOAL: normalize m/l/c/v/y/re/h into move, line, cubic and close
segments; record S/s/f/F/f*/B/B*/b/b* with distinct fill rules and
explicit close behavior. n discards the path. Preserve open stroke
ends, implicit fill closure semantics, subpath continuation after
close, rectangle orientation and original paint order. Reuse the
graphics state machine and capture a bounded snapshot at paint.
Coordinates remain in local user space with CTM; page/device
transformation, clipping, text, resources and rasterization are
not implemented. State changes within a path are rejected.
Strict limits: 100000 total constructed segments including discarded
paths, 8192 paint records, existing numeric/stack/dash limits.
Reject missing current points, unfinished paths/stacks and unsupported
clipping. No new dependencies.

ACCEPTANCE: eight synthetic tests for rectangle orientation, cubic
shorthand/close continuation, paint mode, cross-stream state snapshot,
discard, malformed transitions/numeric bounds, unfinished paths/stacks
and aggregate segment/paint limits. P-PDF.18 exact-SHA CI is in
progress at candidate creation. Local compile/fmt/clippy/tests
NOT RUN. No merge/release.

CI follow-up: workspace run 49376187331 on b275d38 failed Cargo
Check and Windows Test Workspace with E0277 in the instruction-test
fixture: &Vec<u8> does not implement Read. Use body.as_slice(),
matching the existing envelope fixture contract. This is a test
fixture correction, not a production API change. Exact new SHA
compile, fmt, clippy and tests still require CI. No merge/release.

## P-PDF.21 - Bounded page viewport

GOAL: map default user space to continuous top-left/y-down device
coordinates with the resolved visible CropBox, clockwise Rotate,
UserUnit, physical DPI and zoom. Provide inverse mapping and an
explicit local paint point + CTM projection. No automatic clipping,
stroke-width transformation or rasterization. Pixel allocation is
not performed. Ceil dimensions only; point coordinates are not
rounded or clamped. Strict policy: DPI 36-1200, zoom 0.01-64,
32768 pixels per axis and 64 Mi pixels total; validate finite
coordinates, matrix coefficients and scale. Reuse canonical page
layout validation and return typed errors.

ACCEPTANCE: six integration tests of rotations and inverse mapping,
nonzero crop, DPI/zoom/UserUnit, inherited crop, CTM order,
invalid settings and size/coordinate limits. Prior exact SHA
3cc7876 workspace-ci 49382089498, community-preview 49382089455
and reachability audit 49382089372 all PASS (125 PDF tests on
Windows/Linux). New local Rust compile/fmt/clippy/tests NOT RUN.
No dependency changes, merge or release.

## P-PDF.22 - Unmanaged device color preview

GOAL: convert existing PdfDeviceColor values to deterministic RGB8
preview bytes. DeviceGray replicates its channel, DeviceRGB retains
channel order, DeviceCMYK uses the explicit approximate formula
(1 - component) * (1 - black). Round to nearest byte with ties upward.
Reject invalid public components including NaN/infinity, keep original
device colors and existing interpreter clipping unchanged. No ICC
profile, output intent, calibrated color, spot color, transparency,
gamma transform or print-accurate color claim. No new dependencies.

ACCEPTANCE: six public API tests for gray, RGB order and rounding,
CMYK primaries and mixed values, all invalid component positions,
and all 256 RGB byte round trips. Also apply the two exact rustfmt
hunks from workspace CI 49386114833, job 151997503601 on 9e5e018.
That commit's Linux tests passed; Windows was pending at review.
New local Rust compile/fmt/clippy/tests NOT RUN. No merge/release.

## P-PDF.23 - Initial polygon-fill raster

GOAL: create an opaque RGB8 row-major white page buffer from the
canonical vector and viewport APIs. Fill straight-edged subpaths by
pixel-center scanline intersections, NonZero/EvenOdd winding rules,
implicit closure and ordered overpainting. Apply CTM and rotated crop;
clip writes to the visible pixel-center region, not arbitrary PDF
clip paths. Keep strict 16 Mi pixel allocation cap, fallible primary
buffer reservation and 64 Mi work units (edge scan/sort proxy and
pixel writes). No stroke, curve flattening, antialiasing, transparency,
text or image rendering: unsupported operations return errors rather
than a misleading partial image. No new dependencies.

ACCEPTANCE: seven synthetic PDF tests for pixels/background, winding,
open triangle and paint order, CTM/rotation, off-page/fractional crop,
unsupported paints and allocation/work caps. Prior 5cbc36c CI pending;
local Rust compile/fmt/clippy/tests NOT RUN. No merge/release.

## P-PDF.24 - Adaptive cubic fill rasterization

GOAL: flatten cubic curves after CTM and viewport projection using
De Casteljau subdivision, 0.25-pixel finite-chord control distance,
18-level depth cap, 200000 edges per paint and existing shared work
budget charged per subdivision node. Finite-segment distance handles
collinear overshoot and coincident endpoints; reject excessive
subdivision rather than silently approximating beyond tolerance.
Reuse the existing scanline fill and public raster API. No strokes,
antialiasing, text or image rendering. No dependencies.

ACCEPTANCE: five additional synthetic tests covering curved cap,
coincident endpoints, straight cubic, transformed equivalence and
subdivision limits. Preserve stroke rejection and legacy public
UnsupportedCurve variant for compatibility. Apply exact color-test
rustfmt correction from 5cbc36c CI job 152001141966. That run's
platform tests were pending when this candidate was prepared.
Local compile/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.24 review follow-up: the original excessive-subdivision test
at 1200 DPI and 64x zoom exceeded the projected-coordinate limit
before reaching subdivision. Reduce its control/end coordinates to
750000000 (projected 8e11), keeping the stress case within the
projection contract. An independent JavaScript numerical check
confirmed the curved-cap and loop pixel expectations and that the
adjusted stress curve exceeds depth 18. This is not a Rust test run.
Windows tests on 5cbc36c: 137 PASS, including all six color tests.
New candidate compile/fmt/clippy/tests still unverified.

## P-PDF.25A - Solid linear stroke outlines

GOAL: implement positive-width straight subpath strokes, butt/square
caps, bevel/miter joins with miter-limit fallback, closed subpaths
and fill-then-stroke paint order. Construct outline components in
user space, project through the CTM and reuse the existing bounded
NonZero scanline fill. Opposite turns are normalized to consistent
winding. Shared work/edge budgets apply. Preserve the existing
fill-only API contract; the path API uses the same internal raster
pipeline. Hairlines, dashed strokes, round caps/joins, degenerate
segments and curved strokes remain explicit errors. No dependencies.

ACCEPTANCE: five synthetic tests of cap extent, miter/bevel fallback,
closed fill+stroke, anisotropic CTM and unsupported modes.
Prior 5cbc36c Windows and Linux 137 tests each PASS; format correction
and P-PDF.23/24 activated at 3638ba7. Their CI is pending.
New candidate Rust compile/fmt/clippy/tests NOT RUN. No merge/release.

## P-PDF.25B - Round linear stroke caps and joins

GOAL: support line cap 1 and line join 1 using consistently wound
user-space disk polygons unioned with the existing segment strips.
Bound transformed approximation error by the CTM Frobenius norm and
viewport scale; 0.25 pixel sagitta target, maximum 4096 sides per
disk, existing edge/work limits. Project each outline vertex once
and reuse the NonZero scanline fill. No new dependencies.

ACCEPTANCE: four additional tests for round caps versus square
corners, round versus bevel joins, anisotropic CTM and subdivision
limit. Keep hairline, dashed and curved stroke rejection; those
require separate geometry work. P-PDF.23/24 CI was pending at
candidate creation. P-PDF.25A/B local Rust compile/fmt/clippy/tests
NOT RUN. No merge/release.

P-PDF.25B CI follow-up: 3638ba7 Linux 149 PDF tests PASS in
workspace-ci 49389492029. Applied all eight exact rustfmt changes
from job 152009497194 to the stroke candidate; the viewport import
hunk required a context-only adjustment for the new stroke import.
The new exact SHA still requires compile/fmt/clippy/platform tests.
No merge/release.

## P-PDF.25C - Bounded open linear dash runs

GOAL: split positive dash arrays in user-space arclength, repeat odd
arrays over an even effective cycle, normalize phase and restart it
at each original Move. Keep an active run across intermediate vertices
to preserve joins. Feed generated open runs to the existing stroke
outline code so caps, CTM, color and work budgets are shared. Strict
limits: 100000 splitting steps and 100000 output segments per paint;
charge 16 shared work units for every interval including gaps. Reject
floating-point progress loss. Closed dashed seams, zero-length dot
entries, curves and hairlines remain unsupported. No new dependencies.

ACCEPTANCE: six synthetic tests for alternating intervals, odd arrays
and phase, vertex continuity, subpath reset, cap extent and rejection
of unsupported/expansive inputs. Prior SHA 3638ba7 Windows/Linux 149
PDF tests each PASS. Stroke candidate d9dbe58 activated; its CI is
pending. New exact SHA Rust compile/fmt/clippy/tests NOT RUN.
No merge/release.

P-PDF.25C review: d9dbe58 workspace-ci 49390911475 Windows and
Linux each 158 PDF tests PASS. Applied eight rustfmt hunks from
job 152014548435, preserving the new zero-entry rejection fixture.
Adjusted the dash phase-reset fixture to width 2 so its sampled
rows are strictly inside both strokes, not on the excluded edge
of the half-open pixel-center rule. New exact SHA tests and quality
checks remain pending. No merge/release.

P-PDF.25C verification: exact SHA 5bbd10b workspace-ci 49392421011
Windows and Ubuntu each 164 PDF tests PASS, frontend/web/WASM PASS.
Community-preview 49392421031 and reachability audit 49392421053
PASS. Rust quality failed Format only; apply all five exact hunks
from job 152019912288. Clippy was not reached. New exact SHA CI
remains required. No merge/release.

## P-PDF.25D.1 - Round solid cubic strokes

GOAL: reuse the bounded cubic subdivision routine for stroke centerlines
in user space, with device-scale-aware tolerance. Render the round
offset outline through the canonical stroke pipeline, preserving CTM,
original colors, caps and joins. Split 0.25 pixel geometric tolerance
between centerline and round polygon approximation. Bound output
segments, recursion, edge count and shared work. Only solid positive
width cubic strokes with round caps and round joins are admitted in
this first subset; dashed curves, other curve join/cap styles, zero
width, zero-length collapsed leaves and closed dashed seams remain
explicit errors. No new dependencies.

ACCEPTANCE: five tests for arch versus chord, flat cubic equivalence,
anisotropic CTM, unsupported dashed curves and subdivision limit.
Previous SHA 5bbd10b Windows/Linux 164 each PASS; five rustfmt hunks
corrected at 7f2e9ce. New candidate Rust compile/fmt/clippy/tests
NOT RUN. No merge/release.

## P-PDF.25E.1 - Closed linear dash seams

GOAL: close the final linear edge using the existing phase cursor.
When painted runs meet at the original seam, rotate only that
subpath's generated segments and remove the redundant Move so the
stroke outline emits a join. A wholly painted loop gets Close.
Do not join through a gap, and do not carry phase across subpaths.
Charge seam traversal/reordering to the existing work budget;
preserve splitting, segment and edge limits. No new dependencies.
Zero-entry patterns, dashed cubics, hairlines and non-round curved
stroke variants remain unsupported; defer those independently.

ACCEPTANCE: five synthetic tests for painted seam join, initial gap,
fully painted closed loop, explicit return before Close, and independent
closed subpaths. Prior exact SHA 7f2e9ce Rust quality and Ubuntu
tests PASS; Windows was pending during this review. The parent cubic
stroke candidate and this follow-up are not yet verified by Rust CI.
No merge/release.

## P-PDF.25F.1 - Linear device hairlines

GOAL: interpret zero-width linear strokes as a nominal one-pixel
device-space outline. Resolve positive dash patterns in user space
before mapping the resulting linear runs; reuse the canonical
stroke outline and scanline pipeline with a one-pixel width and
device-space caps/joins. Do not change nonzero stroke behavior.
Guard transformed coordinates, allocation and shared work; reject
collapsed segments and cubic hairlines. This pixel-center preview
does not claim exact device-specific thin-line adjustment or
guaranteed continuous one-pixel coverage at every diagonal.
No new dependencies.

ACCEPTANCE: four synthetic tests for zoom-invariant width,
anisotropic CTM, user-space dash lengths and unsupported geometry.
Prior exact SHA 7f2e9ce workspace-ci 49396948838 all six jobs PASS,
164 PDF tests per OS on the prior verified baseline. Cubic/closed
dash candidates activated at bf48e35; new CI is pending. Hairline
candidate Rust compile/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.25F.1 verification: bf48e35 workspace-ci 49398939943
Windows/Ubuntu each 174 PDF tests PASS, web/frontend/WASM PASS.
Rust quality failed Format only; applied all five exact test-file
format hunks from job 152043073922 to the hairline candidate.
Clippy was not reached. New exact SHA CI required. No merge/release.

## P-PDF.26 - Bounded 2x2 antialiasing preview

GOAL: optional four-sample-per-pixel path rasterization using the
canonical painter at a doubled internal viewport. Preserve original
output dimensions, crop clipping, paint order, user-space dashes
and one-output-pixel nominal hairline width. Resolve RGB8 samples
with rounded box averaging in place (no second full page allocation).
Existing public non-AA APIs remain unchanged. Existing 16 Mi pixel
cap applies to the full padded sample grid; resolve work is charged
to the shared page budget. This is a fixed-grid opaque preview, not
ICC-managed or exact analytic coverage. No new dependencies.

ACCEPTANCE: six synthetic tests for integer fill equivalence,
fractional coverage, paint order, fractional crop, hairline width
and sample-buffer limit. Prior exact SHA ef17f0e workspace-ci
49400309568, community-preview 49400309552 and reachability
49400309503 all PASS. New exact SHA Rust compile/fmt/clippy/tests
NOT RUN. No merge/release.

## P-PDF.27 - Bounded RGB8 PNG output

GOAL: encode an already-rendered opaque PdfRasterPage into PNG bytes,
using the existing pinned flate2 dependency. Write signature, IHDR,
one zlib IDAT stream, and IEND; use filter None per row, top-left
row order, RGB8 samples and CRC32 for each chunk. Compress directly
into the final bounded buffer with one fallibly allocated row scratch.
Enforce 64 MiB encoded output limit, existing raster dimensions and
pixel count; distinguish allocation, compression and limit failures.
No filesystem access, new dependencies, alpha, ICC or metadata.

ACCEPTANCE: three integration tests of independent chunk CRC,
zlib-decompressed RGB row order, AA sample preservation and
determinism/white background; two unit tests for CRC golden values
and bounded writer failure. Previous exact SHA ef17f0e 178 PDF tests
per OS PASS. P-PDF.26 active deba2d7 CI pending during development.
New PNG candidate Rust compile/fmt/clippy/tests NOT RUN.
No merge/release.

P-PDF.27 CI review: exact SHA deba2d7 workspace-ci 49464014674
Windows and Ubuntu each 184 PDF tests PASS; web/frontend/WASM PASS.
Rust quality failed Format only. Applied both exact rustfmt hunks
from job 152267857605. PNG candidate still requires exact SHA CI.
No merge/release.

## P-PDF.28A - Desktop read-only viewer session

GOAL: add the native desktop dependency on the PDF crate and a
PdfDesktopService that owns one validated immutable byte snapshot.
Open from an already authorized reader; replace the session only
after ingress and layout validation. Expose page count, bounded
zero-based page preview, zoom, optional AA and PNG bytes through the
existing renderer and encoder. Close releases the snapshot. No file
write, new external dependency, IPC registration or frontend entry
yet. Writer PDF export and Sheet behavior remain unchanged.
Unsupported page content is a typed error, not a blank image.

ACCEPTANCE: four desktop service tests covering navigation, zoom,
PNG dimensions, invalid index/zoom, failed-open rollback, close,
and unsupported-page isolation. Prior exact SHA deba2d7 184 PDF
tests per OS PASS; PNG candidate and two format corrections
activated at e739ef2. New desktop candidate compile/fmt/clippy/tests
NOT RUN. Native controller/DTO and SolidJS integration follow after
backend validation; no merge/release.

P-PDF.28A review: e739ef2 workspace-ci 49466136886 Windows/Ubuntu
189 PDF tests per OS PASS, including five PNG tests. Frontend/web/WASM
PASS. Rust quality failed Format only; applied all three exact hunks
from job 152274936639. Desktop service still requires exact SHA CI.
No merge/release.

## P-PDF.28B.1 - Native viewer IPC boundary

GOAL: register one PDF state and four viewer commands in the existing
Tauri composition root. Open requires a native file picker, not an
arbitrary renderer-supplied path. Only a selected regular file is
opened read-only; canonical bounded ingress validates content.
Cancellation retains the old session. Render PNG as binary IPC,
not a JSON byte array. Native picker and render run on blocking
workers; nonwaiting exclusive state access rejects overlapping
operations. No new capability, CSP change or external dependency.
Stable redacted error codes; no raw filesystem paths in results.
Writer/Sheet commands remain unchanged. No frontend integration yet.

ACCEPTANCE: one concurrency unit test and two DTO contract tests.
Native dialog/IPC smoke NOT RUN. Prior e739ef2 189 PDF tests per OS
PASS; three exact format corrections and desktop service activated
at 36b37be. New candidate build/fmt/clippy/tests NOT RUN.
No merge/release.

## P-PDF.28B.2 - SolidJS desktop preview surface

GOAL: activate the existing Start Center PDF card and compose a
read-only PDF shell using the shared titlebar and theme tokens.
Use binary Tauri response -> validated PNG signature -> data URL
under the unchanged CSP. Single-flight session service coordinates
open/cancel, bounded page navigation, zoom, AA, close and home.
Clear stale preview on render failure, preserve existing session
on cancelled/failed open. Add UTF-8 Turkish and English labels.
No arbitrary file path, new dependency, file association, export
write or permission change. Native and GUI smoke remain required.

ACCEPTANCE: four frontend service tests and one Start Center
dispatch test. Prior active 36b37be workspace-ci 49467080918 was
pending during development; native IPC candidate c471597 and this
frontend candidate remain unverified. No merge/release.

P-PDF.28C verification: exact SHA 36b37be workspace-ci 49467080918
Windows and Ubuntu each passed 189 PDF crate tests and four desktop
PDF service integration tests. Frontend/web/WASM PASS. Rust quality
failed Format only; applied four exact hunks from job 152278050044.
Native IPC and frontend candidate require exact SHA build, fmt,
clippy, tests and real desktop smoke. No merge/release.

P-PDF.29 verification: exact SHA 1febdc1 workspace-ci 49467945310
Windows/Ubuntu Rust tests, frontend (162 tests), web and WASM PASS.
Rust quality failed Format only; applied six exact hunks from job
152280886239. Linux preview build PASS; Windows packaging pending
at review. Per owner request, manual desktop acceptance and package
installation are deferred to a consolidated milestone. Retain CI
and source-level regressions; no release.

## P-PDF.30A - Font resource resolution

GOAL: resolve the selected classic page's nearest Resources
dictionary, supporting direct and single-hop indirect Resources,
Font maps and individual font dictionaries. Reuse the validated
classic tree and exact-generation dictionary index. Inheritance
uses the nearest dictionary as a whole, never merges font maps.
Bound the ancestry walk and number of font bindings (64).
Return inert subtype, BaseFont, reference and dictionary metadata.
No embedded font loading, glyph execution, external font lookup,
text decoding or renderability claim yet. No new dependencies.

ACCEPTANCE: six source-level tests for inherited indirect resources,
local shadowing, absent/null/empty semantics, malformed definitions,
exact-generation references, index bounds and font-binding limits.
Manual desktop smoke and installation remain consolidated per
owner request. New candidate Rust compile/fmt/clippy/tests NOT RUN.
No merge/release.

## P-PDF.30B - Explicit simple-font encoding

GOAL: resolve one-byte glyph names for Type1/TrueType fonts with
explicit WinAnsiEncoding or MacRomanEncoding. Use PDF encoding
table semantics rather than operating-system byte decoding. Apply
direct Encoding dictionary Differences with a bounded sequential
code cursor, explicit .notdef, and strict duplicate/range checks.
No built-in font default guessing, indirect encoding resolution,
MacExpert, composite fonts, Unicode extraction or rendering.
Predefined table values cross-checked against installed ReportLab
PDF encoding data (no runtime dependency). No new dependency.

ACCEPTANCE: six integration tests and one table shape unit test.
Turkish glyph name overrides include Gbreve, Idotaccent, Scedilla,
gbreve, dotlessi and scedilla; actual glyph/Unicode support follows.
Prior active eb5bbf2 CI 49469307927 pending during development.
Candidate compile/fmt/clippy/tests NOT RUN. Consolidated desktop
acceptance remains deferred per owner request. No merge/release.

P-PDF.30B review: prior exact SHA eb5bbf2 Rust quality failed
Format; applied four exact rustfmt hunks from job 152285378928.
Simplified equivalent nested optional dictionary checks in the font
resource and encoding modules. Clippy and exact candidate tests
remain unverified. No merge/release.

## P-PDF.30C - Simple font metrics and horizontal advance

GOAL: interpret explicit FirstChar/LastChar/Widths for Type1 and
TrueType simple fonts. Bound byte codes to 256 slots, require exact
array length, retain fractional and explicit zero widths, reject
invalid/negative metrics. Use FontDescriptor MissingWidth (default
zero). Resolve a single-hop indirect descriptor only in the same
validated page resource context; reuse the existing indexed font
reader. Calculate bounded text-space advance from width, font size,
character spacing, byte-32 word spacing and percentage scaling.
No guessed built-in metrics, indirect Widths arrays, composite
fonts or glyph rendering yet. No new external dependencies.

ACCEPTANCE: eight synthetic integration tests. Prior exact SHA
eb5bbf2 Ubuntu six font resource tests PASS, Windows pending at
initial review; prior four format hunks already applied to parent.
New metrics and encoding candidate compile/fmt/clippy/tests NOT RUN.
Consolidated manual acceptance remains deferred. No merge/release.

P-PDF.30C review: exact SHA cb9a8f4 Rust quality failed Format;
applied 18 exact rustfmt hunks from job 152287910379. Rust tests
pending at review; no Clippy PASS claim. No merge/release.

P-PDF.30B regression correction: exact SHA cb9a8f4 Ubuntu unit test
predefined_rows_have_exact_slot_counts failed (15 != 16). The
MacRoman 0x90 row lacked odieresis at 0x9A, shifting subsequent
codes. Corrected the row and checked all 22 static table rows
against locally installed ReportLab reference encoding data.
Added assertions for 0x9A, 0x9F and 0xA0 to the existing integration
test. Rust runtime regression remains NOT RUN for this correction.
No merge/release.

## P-PDF.30D - Horizontal text layout state

GOAL: evaluate a strict text-only classic page program using the
existing indexed font resources and explicit simple-font metrics.
Cache metrics once per font binding. Implement BT/ET, Tf, Tc, Tw,
Tz, TL, Ts, Tr (0..3), Tm, Td, TD, T*, Tj, TJ and quote operators.
Keep text and line matrices distinct. Combine em size/scale/rise,
text matrix and graphics CTM; record byte codes and positioned
matrices with source offsets, colors and advance. Text parameters
survive BT/ET and stream boundaries, and q/Q outside BT restores
them. Enforce numeric bounds and 100k glyph records. No path/text
composition, clip modes, Unicode decoding, glyph outlines or pixel
painting yet. No new external dependencies.

ACCEPTANCE: eight integration tests covering spacing, adjustment,
line moves, quote operators, CTM/rotation/rise, state persistence,
invalid transitions and numeric/glyph limits. Prior active cb9a8f4
workspace-ci 49470070372 Format failed, 18 exact hunks fixed in parent.
Rust tests pending at review. New candidate build/fmt/clippy/tests
NOT RUN. Manual acceptance deferred. No merge/release.

P-PDF.30D candidate rebased on MacRoman regression correction
445c240. Keep inactive until corrected baseline CI is confirmed.

## P-PDF.30E - Bounded glyph-name Unicode fallback

GOAL: map explicit simple-font glyph names to Unicode using the
WinAnsi/MacRoman name subset and Turkish extensions, conventional
suffix/underscore handling, uniXXXX and uXXXXX scalars. Preserve
ligatures as their mapped values, reject invalid scalars and never
guess unknown codes. Cache each used font map once; reuse text
layout and resolved font resources without repeating traversal.
Produce source-order UTF-8 text with one byte range per positioned
glyph. Bound output to 4 MiB and retain the 100k glyph limit.
An explicit ToUnicode map is rejected until its parser is implemented;
no silent fallback, no inferred reading order or whitespace.
No new dependencies; named values checked against local fontTools
AGL reference values during development (no runtime dependency).

ACCEPTANCE: five font Unicode tests and two page-level extraction
tests. Prior exact SHA 445c240 workspace-ci 49470848974 pending
during development. Candidate exact SHA compile/fmt/clippy/tests
NOT RUN. No actual glyph rendering or release.

P-PDF.30E static review: all 231 distinct names used by the two
predefined encoding tables and Turkish extensions have a Unicode
mapping; 95 ASCII and 96 Latin-1 table slots verified. Corrected
unknown-glyph negative fixture to avoid the reserved u prefix.
This is static coverage, not a Rust test result. Baseline Rust
quality PASS; Windows/Ubuntu runtime tests pending.

## P-PDF.30E.2 - Bounded simple ToUnicode CMap grammar

GOAL: parse decoded single-byte ToUnicode data without executing
PostScript. Recognize the conventional resource wrapper or a bare
begincmap/endcmap body, inert supported metadata, codespace ranges,
bfchar, scalar bfrange and array bfrange. Decode UTF-16BE including
surrogate pairs and multiple scalars. Reject overlapping codespaces,
duplicate mappings, invalid code widths/UTF-16, range overflow,
trailing instructions and unsupported resource operators. Bound input
to 256 KiB, block count to 100, destination to 64 bytes and mapped
codes to 256. No external resources or dependencies. Stream lookup
and page extraction integration are the next separate step.

ACCEPTANCE: eight integration tests. Prior exact SHA 445c240
workspace-ci 49470848974 Rust quality and Ubuntu Rust tests PASS;
Windows pending during development. Text layout, glyph fallback
and CMap candidate tests/build/fmt/clippy NOT RUN. No merge/release.

P-PDF.30E.2 review: exact SHA 0ae5490 Rust quality failed Format;
applied 38 exact rustfmt hunks from job 152293674476. Runtime
Rust tests pending at review. No Clippy PASS claim. No merge/release.

## P-PDF.30E.3 - ToUnicode stream integration

GOAL: resolve explicit ToUnicode references through the same exact
generation object index already used by text layout. Reuse the
existing Length-bounded stream reader and ordered filter decoder;
each resource stage and raw CMap input is limited to 256 KiB,
with a shared 64 MiB resource decode work budget per selected page.
Use explicit maps in preference to name fallback. Missing explicit
slots, malformed references, invalid UTF-16 or failed filters are
typed errors, never guessed text. Reject UseCMap and external streams.
Absent/null ToUnicode retains existing fallback behavior. Keep
the same glyph positions and UTF-8 ranges. No new dependencies.

ACCEPTANCE: eight integration tests, including Flate, precedence,
generation validation, fallback, missing slots, external/inherited
maps and expansion limits. Prior 0ae5490 workspace-ci 49471784339
Format failed; 38 exact hunks applied in parent. Runtime CI pending
at review. New candidate compile/fmt/clippy/tests NOT RUN.
Single-byte fonts only; no glyph rendering or release.

## P-PDF.30F.1 - Standalone TrueType table directory

GOAL: parse standalone TrueType sfnt 0x00010000 directories with
borrowed, exact table slices. Limit input to 16 MiB and records to
256. Validate sorted unique printable tags, aligned offsets, file
and directory bounds, and disjoint nonempty table regions. Ignore
untrusted accelerator hints; binary search validated records.
Provide explicit per-table checksum verification including virtual
zero padding and the head adjustment exception, following the
OpenType file format specification:
https://learn.microsoft.com/en-gb/typography/opentype/spec/otff
No TTC, WOFF, CFF/OpenType outlines, required-table semantic checks,
hint execution or glyph rendering yet. No new dependencies.
Checksum verification is separate from structural parsing and
does not establish authenticity or complete font validity.

ACCEPTANCE: eight synthetic integration tests. Baseline 0ae5490
workspace-ci 49471784339 Windows and Ubuntu text layout (8),
Unicode (7) and CMap (8) tests PASS; Rust quality Format failed,
38 exact hunks applied in parent. Activated ToUnicode integration
98edd35 after verified prior runtime checks. New candidate exact
SHA compile/fmt/clippy/tests NOT RUN. No merge/release.

## P-PDF.30F.2 - TrueType geometry metadata and glyph locations

GOAL: compose the existing sfnt directory with required head, maxp,
loca and glyf tables. Validate the fixed head/maxp versions and lengths,
head magic, units per em, ordered signed bounds, glyph data format,
nonzero glyph count and exact location entry count. Support short
(doubled offsets) and long byte offsets; require ordered in-bounds
locations and zero initial offset in this strict profile. Empty glyphs
are allowed; trailing unused glyf bytes never become glyph data.
Expose exact borrowed glyph slices and inert declared maxp limits.
No glyph header/outline parsing or hint execution yet. Per-table
checksums remain an explicit separate check. No new dependencies.

REFERENCES: OpenType head, maxp and loca specifications:
https://learn.microsoft.com/en-us/typography/opentype/spec/head
https://learn.microsoft.com/en-us/typography/opentype/spec/maxp
https://learn.microsoft.com/en-us/typography/opentype/spec/loca

ACCEPTANCE: eight synthetic integration tests. Prior active 98edd35
workspace-ci 49472837746 Rust checks pending at review. Directory
and face candidate compile/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.30F.2 review: active 98edd35 Rust quality failed Format;
applied 12 exact rustfmt hunks from job 152297211950.
Frontend, web and WASM PASS; Rust runtime tests pending at review.
TrueType directory and face candidate tests NOT RUN. No release.

## P-PDF.30F.3 - TrueType Unicode cmap

GOAL: read the cmap from the validated face and maxp glyph count.
Support Unicode format 4 segment delta and relative glyph-array
offsets, and format 12 sequential groups including supplementary
scalars. Prefer full Unicode over BMP, with deterministic Windows
priority within the supported formats. Validate selected subtable
length, segment order, sentinel, range offsets, group ranges and
all glyph IDs; glyph zero means missing. Format 4 uses a bounded
65536-slot map and format 12 uses bounded sorted groups. No shaping,
variation selectors, symbol remapping or fallback from a malformed
selected table. No new dependencies.
Reference: https://learn.microsoft.com/en-us/typography/opentype/spec/cmap

ACCEPTANCE: eight synthetic integration tests. Previous exact SHA
98edd35 workspace-ci 49472837746 passed eight ToUnicode integration
tests on both Windows and Ubuntu; 12 format hunks fixed in parent.
Activated directory and face commit 64f2edb after prior runtime
checks. New cmap candidate compile/fmt/clippy/tests NOT RUN.
No merge/release or actual glyph painting.

P-PDF.30F.3 review: active 64f2edb Rust quality failed Format;
applied 26 rustfmt hunks from job 152304714182, preserving the
new cmap export in overlapping lib.rs context. Ubuntu directory/face
tests (16) PASS; Windows pending at review. Candidate tests NOT RUN.
No release.

## P-PDF.30F.4 - TrueType horizontal metrics

GOAL: resolve hhea and hmtx in the existing validated face context.
Validate the fixed header, reserved fields, metric format, exact
record count and byte length against maxp. Borrow hmtx rather than
expand repeated advances. Retain signed header metrics and bearings,
zero-width glyphs, and the last explicit advance for trailing glyphs.
Check declared advanceWidthMax against explicit records. Do not
use hhea line metrics as universal platform typography policy.
No glyph geometry, shaping, kerning, variation interpolation or
hint execution. PDF widths remain authoritative for PDF advances.
No new dependencies.
References:
https://learn.microsoft.com/en-us/typography/opentype/spec/hhea
https://learn.microsoft.com/en-us/typography/opentype/spec/hmtx

ACCEPTANCE: eight synthetic tests including two face-level tests.
Active 64f2edb workspace-ci 49475122031 Ubuntu directory/face tests
16 PASS, Windows pending at initial review. Rust quality Format
failed; 26 hunks fixed in parent. New cmap and metrics candidate
compile/fmt/clippy/tests NOT RUN. No merge/release.

## P-PDF.30F.5A - TrueType simple glyph records

GOAL: decode bounded simple glyf records from the exact loca slice.
Read ordered inclusive contour endpoints, expand packed flags and
decode signed short/long coordinate deltas into on/off-curve design
points. Preserve overlap metadata and instruction length; skip all
hint bytecode without executing it. Support empty glyphs and zero
contour records. Enforce independent limits (256 KiB record,
16384 points, 4096 contours, 32768 instruction bytes), checked
coordinate sums, bounding-box containment and at most three zero
padding bytes. No allocations from untrusted maxp maxima.
Composite outlines, implicit quadratic midpoint expansion,
hinting, variation and actual painting remain separate steps.
Reference: https://learn.microsoft.com/en-us/typography/opentype/spec/glyf
No new dependencies.

ACCEPTANCE: nine synthetic tests including exact face-level slicing,
malformed/truncated flags and deltas, budget and padding checks.
Prior 94849da workspace-ci 49475893090 Rust checks pending at review.
New simple-glyph candidate build/fmt/clippy/tests NOT RUN.
Manual acceptance remains consolidated. No merge/release.

P-PDF.30F.5A review: active 94849da Rust quality failed Format;
applied 21 rustfmt hunks from job 152307253854, preserving
new glyph exports. Frontend, web and WASM PASS; prior Rust runtime
checks pending at review. New candidate Rust tests NOT RUN; local
Rust toolchain unavailable. No merge/release.

## P-PDF.30F.5B - TrueType outline decomposition

GOAL: convert validated simple glyph point arrays to the existing
PdfPathSegment representation without introducing a second renderer.
Resolve cyclic starts, implied on-curve midpoints (including half
design units), all-off-curve contours, straight segments and final
control-point closure. Elevate quadratic curves to equivalent cubic
curves, preserving contour order and winding. Keep original font
design coordinates; no hinting, scaling, paint or raster integration.
Allocation is bounded by source points plus two records per contour.
No new dependencies.
References: https://freetype.org/freetype2/docs/glyphs/glyphs-6.html
https://learn.microsoft.com/en-us/typography/opentype/spec/glyf

ACCEPTANCE: eight synthetic integration tests covering linear and
quadratic paths, consecutive controls, rotated starts, closure,
fractional midpoints, degenerate and empty contours. Previous active
94849da workspace-ci 49475893090 Windows/Ubuntu runtime PASS;
16 cmap/metrics tests PASS per OS; Format failed, 21 hunks applied
in 85c20de. Activated simple-glyph candidate 85c20de. New outline
candidate compile/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.30F.5B review: active 85c20de workspace-ci 49476855944
Windows/Ubuntu simple glyph tests 9/9 PASS per OS. Format failed;
applied 13 rustfmt hunks from job 152310444169. Clippy not run.
New outline candidate tests NOT RUN. No merge/release.

## P-PDF.30F.6A - Bounded XY-positioned composite glyphs

GOAL: resolve simple and composite glyphs through the validated face,
reuse existing cubic outline paths and apply signed XY offsets,
F2DOT14 uniform/axis scales and 2x2 transforms child-first. Support
explicit scaled offsets; default unspecified offsets to unscaled.
Reject unknown/conflicting flags, bad IDs, cycles and malformed
records. Bound depth (16), visits (1024), segments (100000), work
(1000000) and coordinates. Charge record bytes and each transformed
segment, including repeated visits. Skip all hint instructions.
Point-number attachment, device rounding, metric inheritance,
variation, full composite bounds validation and actual painting
remain unsupported. No new dependencies.
Reference: https://learn.microsoft.com/en-us/typography/opentype/spec/glyf

ACCEPTANCE: eight synthetic tests. Active 85c20de simple glyph
9/9 PASS on Windows and Ubuntu; 13 rustfmt hunks applied in parent.
Outline and composite candidate compile/fmt/clippy/tests NOT RUN.
No merge/release. Manual acceptance consolidated.

P-PDF.30F.6A review: 61a6d77 workspace-ci 49485978545 Windows and
Ubuntu outline/composite tests 16/16 PASS per OS. Web, frontend,
WASM, community preview and reachability PASS. Rust quality Format
failed; applied 29 exact rustfmt hunks from job 152340681445.
Clippy and new commit verification NOT RUN. No merge/release.

## P-PDF.30F.6B - Original contour-point attachments

GOAL: preserve original contour point indices independently of cubic
segments, including off-curve points and nested component numbering.
Read unsigned byte/word attachment indices and align the transformed
child anchor to the previously assembled local parent anchor. First
component still requires XY placement. Reject missing points (including
unsupported phantom references), maintain cycle and transform limits,
bound expanded points to 65536 and charge point work in addition to
segments. No separate renderer or new dependencies. Existing XY paths
retain their geometry; expanded work accounting is stricter.
Metric inheritance, phantom points, hinting and device rounding remain
unsupported. Reference: https://learn.microsoft.com/en-us/typography/opentype/spec/glyf

ACCEPTANCE: six new synthetic attachment tests (including original
control points, nested local numbering, transformed child anchors,
word indices and missing references). Prior active 61a6d77 runtime
outline/composite 16/16 PASS per OS; 29 rustfmt hunks in parent.
New candidate compile/fmt/clippy/tests NOT RUN; no local Rust toolchain.
No merge/release. Manual acceptance consolidated.

P-PDF.30F.6B review: active f788339 workspace-ci 49488265810
Windows and Ubuntu Rust runtime jobs PASS; Rust quality Format
failed (two hunks in job 152348277472), both applied in this candidate.
Clippy NOT RUN. No merge/release.

## P-PDF.30F.7 - Static composite horizontal metric inheritance

GOAL: extend the existing bounded TrueType outline expansion to expose
the selected horizontal metric source and hmtx advance/left bearing
alongside unhinted geometry. Follow USE_MY_METRICS recursively; otherwise
retain the glyph's own metrics. Preserve geometry-only API behavior.
Positive axis scaling and offsets do not scale the inherited metric.
Reject multiple sources and rotated, sheared, reflected or degenerate
metric-source transforms in this conservative profile. Reuse existing
face, recursion and work limits and validated hhea/hmtx tables.
PDF text advances remain authoritative. Right bearings, phantom
points, hints, variations and rasterization remain outside this stage.
No new dependencies.
Reference: https://learn.microsoft.com/en-us/typography/opentype/spec/glyf

ACCEPTANCE: seven synthetic integration tests for own and inherited
metrics, nested selection, point placement, ambiguous source,
unsupported transform, missing tables and cycles. Candidate
compile/fmt/clippy/tests NOT RUN locally (Rust toolchain unavailable).
No merge/release. Manual acceptance consolidated.

P-PDF.30F.7 review: active 996ce03 workspace-ci 49489984227
Windows and Ubuntu composite tests 21/21 PASS per OS, including
seven measured-outline tests. Web, frontend, WASM, reachability and
community preview PASS. Rust quality Format failed; both exact
hunks from job 152354026064 applied here. Clippy NOT RUN.

## P-PDF.30F.8 - Static TrueType glyph raster bridge

GOAL: rasterize one resolved simple or composite glyph into an opaque
RGB8 viewport canvas using the existing PDF polygon fill, adaptive cubic
subdivision, nonzero winding and 2x2 supersampling. Convert design units
to default user space by font size / unitsPerEm and explicit baseline
origin; reuse viewport DPI, rotation, crop and zoom. Share allocation,
edge and raster work limits with the existing page renderer. Reject
nonfinite or invalid placements even for empty glyphs. No additional
raster engine, no new dependencies, no font fallback or PDF text
integration yet. Raw outline origin is retained; no side-bearing or
phantom adjustment, hinting, variation or shaping. Output is a glyph
preview, not a composited PDF page.

ACCEPTANCE: seven synthetic tests cover exact filled pixels,
fractional antialiasing, font size and DPI, composite rotation, empty
and clipped glyphs, invalid input/cycles and sample budget rejection.
Existing page raster tests must remain passing. Candidate local
build/fmt/clippy/tests NOT RUN (no Rust toolchain); remote evidence
pending. Manual acceptance consolidated. No merge/release.

P-PDF.30F.8 review: active 4c3a201 workspace-ci 49497225322
Windows and Ubuntu runtime jobs PASS, including seven glyph raster
tests per OS (28 composite/raster tests on Windows). Rust quality
Format failed; seven exact hunks from job 152378212999 applied
in this candidate. Clippy NOT RUN. Community preview and reachability PASS.

## P-PDF.30F.9 - Embedded simple TrueType resource bridge

GOAL: resolve a selected page font resource by exact name; accept
simple TrueType with direct or indirect FontDescriptor and indirect
FontFile2. Use the same object index, length-based stream reader and
bounded filter pipeline. Length1 must be a positive direct integer
within MAX_TRUETYPE_BYTES and exactly match decoded data; it is
not used for allocation. Reject competing FontFile/FontFile3,
external streams, malformed descriptors and invalid font geometry.
Borrow unfiltered font bytes; own decoded bytes, expose a borrowing
face on demand. Reuse the existing raster bridge, no new dependency.
One selected font per call; existing encoded stream limits remain.
CID fonts, CFF, system fallback, cmap-to-PDF-code rendering, hinting
and mixed page painting remain outside this stage.

ACCEPTANCE: seven synthetic PDF integration tests for direct/indirect
descriptor, Flate, pixel output from embedded program, selection,
length checks, invalid/external references and malformed fonts.
Candidate local build/fmt/clippy/tests NOT RUN (no Rust toolchain).
No merge/release. Manual acceptance consolidated.

## P-PDF.30F.10 - PDF simple TrueType code-to-glyph bridge

GOAL: resolve explicit nonsymbolic simple-font WinAnsi/MacRoman
and supported Differences to glyph names, single Unicode scalars,
and validated Microsoft (3,1) format 4 glyph IDs. Keep ToUnicode
extraction independent from visual selection. Require an explicit
nonsymbolic descriptor flag without Symbolic; no guessed encoding,
alternate glyph names, multiple scalars, symbol cmap, Mac cmap,
post fallback or CID. Unmapped slots remain None; no replacement
glyph is invented. Keep the generic Unicode cmap preference unchanged.
Reuse the same embedded program, index and bounded stream decoder.
No dependencies or page painting changes.
Reference: ISO 32000-1:2008 section 9.6.6.4.

ACCEPTANCE: six synthetic PDF tests for explicit encoding, Turkish
Differences, ToUnicode independence, unmapped names, invalid flags,
missing encoding and unsupported/malformed cmap. Prior d41cf8c CI
49503630798 runtime/quality pending at initial review; no PASS claim
for the previous embedded font tests yet. Candidate local
build/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.30F.9 review: CI 49503630798 Ubuntu workspace tests and
Rust quality failed at compilation E0277 in the synthetic PDF
fixture: read_pdf_envelope requires Read; &Vec<u8> is not Read.
Corrected the fixture to body.as_slice() in the follow-up.
Windows was pending at review. Neither embedded nor mapped-font
tests are verified until a new candidate passes. No runtime
parser behavior or CI gate was changed.

P-PDF.30F.9/10 review: commit 6706399 workspace-ci 49504171600.
Windows and Ubuntu workspace runtime PASS; composite suite 41/41
on each OS, including 7 embedded and 6 mapped font tests.
Rust quality Format failed; 16 exact hunks applied from job
152402089524. Clippy NOT RUN. Community preview and reachability PASS.

## P-PDF.30F.11 - Text-only classic page raster bridge

GOAL: paint supported positioned text into one shared 2x2 sample
canvas in original source order. Use PDF text matrix and widths,
divide its linear em coefficients by unitsPerEm, apply viewport and
nonzero winding. Fill mode 0 and invisible mode 3 only. Reject stroke
text, clipping, mixed paths and unsupported fonts without partial
output. Keep existing path-only APIs unchanged. Load font programs
and face contexts once per visible binding. Bound retained font data
and share decoder work and page raster/outline work; charge each
outline visit including empty leaves. No system fallback or hinting.

ACCEPTANCE: seven synthetic PDF tests for widths, paint order, colors,
horizontal scale/rise, invisible text, missing glyph, stroke and mixed
path rejection, empty page and fractional samples. Candidate local
build/fmt/clippy/tests NOT RUN (no Rust toolchain). No merge/release.

P-PDF.30F.11 review: 82fa446 workspace-ci 49510493253.
Windows and Ubuntu runtime PASS, 48 composite/raster tests on
Windows including seven text raster tests. Rust quality Format failed;
7 exact hunks applied from job 152423668711. Clippy NOT RUN.
Community preview and reachability PASS.

## P-PDF.30F.12 - Mixed classic page raster bridge

GOAL: one instruction traversal dispatches to existing vector and
text state machines, with common graphics-state commands applied
to both. Preserve construction-object boundaries, q/Q restoration,
and exact instruction order, including repeated stream references.
Record bounded path/glyph indices, not sorted byte offsets. Render
into one existing 2x2 sample buffer using common work limits and
font cache, then resolve once. Preserve existing path/text-only APIs.
Unsupported clipping, images, stroke text, and invalid overlapping
construction objects fail without a partial bitmap. No new dependencies.

ACCEPTANCE: six synthetic PDF tests for vector/text/vector overlap,
shared transform/color/stack, parity with existing raster APIs,
invalid interleaving, late unsupported operations and fractional
sample compositing. Candidate local build/fmt/clippy/tests NOT RUN.
No merge/release.

P-PDF.30F.12 review: c32bbf9 workspace-ci 49515050119
Rust quality Format failed; 5 exact hunks applied from job
152439403859. Runtime jobs still in progress at review.
Web, WASM and frontend PASS. Clippy NOT RUN.

## P-PDF.31A - Image XObject resource and sample reader

GOAL: resolve exactly one named image in nearest page Resources,
including indirect Resources/XObject dictionaries. Reuse exact
xref references, stream boundary validation and lossless filter
pipeline. Accept opaque 8-bit DeviceGray and DeviceRGB, default
Decode and no interpolation. Keep raw samples borrowed, decoded
samples owned; expose top-down pixel access without RGB expansion.
Limit binding count to 64, dimensions to 8192 and pixels to 4 Mi.
Require exact decoded sample size. Reject masks, optional content,
non-null DecodeParms (including predictors), JPEG, unsupported
color spaces, and non-image subtypes. Intermediate filter outputs
also limited to expected sample size. No image placement or Do
execution in this stage. No new dependencies.

ACCEPTANCE: ten synthetic PDF tests covering raw RGB/Gray, Flate,
ASCIIHex, inherited indirect resources, shadowing, bad references,
dimensions, pixel and resource limits, decoded size and unsupported
features. Local build/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.31A review: fab0bce workspace-ci 49515715367.
Web WASM artifact: success; Rust tests (ubuntu-latest): success; Web quality: success; Frontend quality: success; Rust tests (windows-latest): in_progress; Rust quality: failure.
6 known formatting hunks applied when available. No unsupported
PASS claim; prior mixed-page Ubuntu suite 54/54, Windows cancelled.

## P-PDF.31B - Affine opaque image paint integration

GOAL: dispatch Do only outside active text/path objects, resolve
nearest XObject map once, preserve source stream/offset and full
CTM in bounded image events. Cache decoded samples by exact object
reference; share retained byte, decoder and raster work budgets
with font/vector processing. Inverse-map sample centers through
the projected image unit square, top-down rows, nearest-neighbor,
half-open bounds, crop and existing 2x2 sample canvas. Reject
singular transforms rather than guessing a filled rectangle.
Preserve source order with path and glyph paints. No new dependencies.
No JPEG, image masks, interpolation, Form XObjects or inline images.

ACCEPTANCE: seven synthetic image paint tests for orientation, scale,
rotation, reflection, shear, ordering, reuse, clipping, fractional
edges, singular transforms, missing names and invalid Do placement.
Candidate local build/fmt/clippy/tests NOT RUN. No merge/release.

P-PDF.31B review: 8f070cc workspace-ci 49516449214.
Ubuntu workspace runtime PASS; image suite 17/17 including seven
image paint tests. Windows pending at review. Rust quality Format
failed; 7 exact hunks applied from job 152444417290.
Web, WASM and frontend PASS. Clippy NOT RUN.

## P-PDF.31C - Packed image samples and bounded predictors

GOAL: support 1/2/4/8/16-bit Gray/RGB with MSB-first packed samples,
byte-aligned rows and big-endian 16-bit samples. Preserve raw
packed data, expose bit depth, scale samples to RGB8 on pixel access
without allocating expanded images. Bound decoded image bytes.
Validate TIFF/PNG predictor parameters against actual dimensions,
channels and bit depth; restrict non-null DecodeParms to a single
Flate or LZW stage. PNG allows exactly one additional tag byte per
row before compaction, then requires exact sample length.
Existing raw/filtered images and mixed painter remain compatible.
JPEG deferred: PDF crate currently has only pinned flate2; no
new dependency or unchecked codec added in this candidate.

ACCEPTANCE: seven synthetic tests covering packed rows, RGB,
16-bit scaling, PNG tags, packed TIFF, geometry and byte limits,
and mixed raster access. Local build/fmt/clippy/tests NOT RUN.
No merge/release.
