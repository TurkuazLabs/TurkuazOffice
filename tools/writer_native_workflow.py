# Dosya Yolu: REPO_ROOT/tools/writer_native_workflow.py
# Amac: Writer native dosya secicisi ile TKO save/open kabul testi
# Modul - FileType: Test - Python
# Version: 0.1.6
# Aciklama: WebDriver ribbon ve X11 GTK dialogu, gercek dosya ve UI kaniti
# Bagimli Oldugu Katman: CI -> Native WebView -> Writer

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

from writer_tko_evidence import verify_document

EDITOR = '.writer-paragraph[contenteditable="true"]'
SAVE = 'button[aria-keyshortcuts="Control+S Meta+S"]'
NEW = 'button[aria-keyshortcuts="Control+N Meta+N"]'
OPEN = 'button[aria-keyshortcuts="Control+O Meta+O"]'
MARKER = 'Turkuaz Office belge: ğüşİöç'
OPEN_DIALOG_TITLE = 'Open File'
TRANSIENT = re.compile(r'window id # (0x[0-9a-fA-F]+)')


def command(*args):
    return subprocess.run(args, text=True, capture_output=True, timeout=5, check=True).stdout


def visible_windows():
    result = subprocess.run(['xdotool', 'search', '--onlyvisible', '--name', '.'],
                            text=True, capture_output=True, timeout=5)
    if result.returncode == 1 and not result.stdout.strip() and not result.stderr.strip():
        return set()
    result.check_returncode()
    return {int(line) for line in result.stdout.splitlines()}


def transient_owner(properties):
    match = TRANSIENT.search(properties)
    return int(match.group(1), 16) if match else None


def owned_dialog(windows, previous, parent, properties):
    matches = [window for window in windows - previous
               if transient_owner(properties(window)) == parent]
    if len(matches) > 1:
        raise ValueError('Ambiguous Writer file chooser')
    return matches[0] if matches else None


def open_dialog_matches(window, parent, pid, properties, title, process):
    # Some GTK open choosers are not transient. Only trust the verified
    # Office process and the exact native chooser title, never an arbitrary window.
    return (title(window) == OPEN_DIALOG_TITLE and process(window) == pid and
            transient_owner(properties(window)) in (None, parent))


def find_open_dialog(windows, previous, parent, pid, properties, title, process):
    matches = [window for window in windows - previous
               if open_dialog_matches(window, parent, pid, properties, title, process)]
    if len(matches) > 1:
        raise ValueError('Ambiguous Writer open chooser')
    return matches[0] if matches else None


def window_properties(window):
    return command('xprop', '-id', str(window), 'WM_TRANSIENT_FOR')


def window_title(window):
    return command('xdotool', 'getwindowname', str(window)).strip()


def window_process(window):
    return int(command('xdotool', 'getwindowpid', str(window)).strip())


def enter_path(dialog, parent, path, mode, pid):
    if mode not in ('save', 'open'):
        raise ValueError('Unsupported native chooser mode')

    def verify_input_target():
        if dialog not in visible_windows():
            raise ValueError('Native chooser no longer visible')
        owned = (transient_owner(window_properties(dialog)) == parent if mode == 'save' else
                 open_dialog_matches(dialog, parent, pid, window_properties, window_title, window_process))
        if not owned or int(command('xdotool', 'getwindowfocus').strip()) != dialog:
            raise ValueError('Native chooser ownership or focus changed')
    def send(*args):
        verify_input_target()
        command('xdotool', *args)

    if mode == 'save':
        # Navigate HOME using GTK, then address the actual Name field and Save
        # button by accessibility rather than relying on keyboard mnemonics.
        send('key', '--clearmodifiers', 'alt+Home')
        time.sleep(1)
        if int(command('xdotool', 'getwindowpid', str(dialog)).strip()) != pid:
            raise ValueError('Native chooser process mismatch')
        subprocess.run([sys.executable, str(Path(__file__).with_name('writer_native_accessibility.py')),
                        '--pid', str(pid), '--filename', path.name], timeout=20, check=True)
    else:
        send('key', '--clearmodifiers', 'ctrl+l')
        send('key', '--clearmodifiers', 'ctrl+a')
        send('type', '--clearmodifiers', '--delay', '30', '--', str(path))
        # GTK may keep the location entry open after Return while completion
        # resolves. Verify the exact typed path and invoke the enabled native
        # Open action instead; the caller still requires chooser closure and
        # the reopened canonical document to match the saved TKO.
        verify_input_target()
        subprocess.run([sys.executable, str(Path(__file__).with_name('writer_native_accessibility.py')),
                        '--pid', str(pid), '--mode', 'open', '--filename', str(path)],
                       timeout=20, check=True)


def chooser_closed(dialog, parent, previous):
    windows = visible_windows()
    for window in sorted(windows - previous - {dialog}):
        owner = transient_owner(command('xprop', '-id', str(window), 'WM_TRANSIENT_FOR'))
        if owner in (dialog, parent):
            raise ValueError('Unexpected modal window during native chooser operation')
    return dialog not in windows


def select_native_file(previous, parent, path, mode, evidence, wait_for, pid):
    log = evidence / f'writer-{mode}-dialog.txt'
    log.write_text(f'mode={mode} parent={parent} pid={pid} previous={sorted(previous)}\n', encoding='utf-8')
    try:
        if mode == 'save':
            dialog = wait_for('owned GTK save chooser', lambda: owned_dialog(
                visible_windows(), previous, parent, window_properties))
        elif mode == 'open':
            dialog = wait_for('verified GTK open chooser', lambda: find_open_dialog(
                visible_windows(), previous, parent, pid, window_properties, window_title, window_process))
        else:
            raise ValueError('Unsupported native chooser mode')
        with log.open('a', encoding='utf-8') as stream:
            stream.write(command('xprop', '-id', str(dialog), 'WM_NAME', 'WM_TRANSIENT_FOR', '_NET_WM_PID'))
        command('xdotool', 'windowfocus', '--sync', str(dialog))
        enter_path(dialog, parent, path, mode, pid)
        wait_for('native chooser closed', lambda: chooser_closed(dialog, parent, previous))
    except Exception:
        # Capture even discovery failures, including each new window's ownership.
        # Never dismiss an unknown alert or send input to an external process.
        try:
            with log.open('a', encoding='utf-8') as stream:
                for window in sorted(visible_windows() - previous):
                    stream.write(f'\nwindow={window}\n')
                    stream.write(command('xprop', '-id', str(window), 'WM_NAME', 'WM_TRANSIENT_FOR', '_NET_WM_PID'))
        except (OSError, subprocess.SubprocessError):
            pass
        for diagnostic in (
            ('xwininfo', '-root', '-tree'),
            ('scrot', '-z', '-o', str(evidence / f'writer-{mode}-dialog-failure.png')),
        ):
            try:
                with log.open('a', encoding='utf-8') as stream:
                    stream.write(command(*diagnostic))
            except (OSError, subprocess.SubprocessError):
                pass
        raise


def choose_file(session, selector, path, mode, evidence, wait_for):
    previous = visible_windows()
    parents = [window for window in previous
               if command('xdotool', 'getwindowname', str(window)).strip() == 'Turkuaz Office']
    if len(parents) != 1:
        raise ValueError('Expected exactly one visible Office window')
    pid = int(command('xdotool', 'getwindowpid', str(parents[0])).strip())
    if pid <= 0 or Path(f'/proc/{pid}/exe').resolve(strict=True) != session.application:
        raise ValueError('Office window process identity mismatch')
    with ThreadPoolExecutor(max_workers=1) as pool:
        chooser = pool.submit(select_native_file, previous, parents[0], path, mode, evidence, wait_for, pid)
        session.click(selector)
        chooser.result(timeout=45)


def writer_state(session):
    return session.execute("""return {
      title: document.querySelector('.office-titlebar__document')?.textContent ?? null,
      status: document.querySelector('.writer-statusbar')?.textContent ?? null,
      active: document.activeElement?.getAttribute('aria-label') ?? null,
      paragraphs: Array.from(document.querySelectorAll('.writer-paragraph')).map(node => ({
        id: node.getAttribute('data-writer-paragraph-id'),
        text: node.textContent,
        children: Array.from(node.childNodes).map(child => ({
          kind: child.nodeName, text: child.textContent,
          run: child.nodeType === 1 ? child.getAttribute('data-writer-run-id') : null
        }))
      }))
    };""")


def expected_writer_state(state, expected_text, expected_path=None):
    return (isinstance(state, dict) and
            [p['text'] for p in state['paragraphs']] == [expected_text] and
            (expected_path is None or state['title'] == expected_path))


def capture_writer_state(session, evidence, label):
    (evidence / f'writer-{label}-state.json').write_text(
        json.dumps(writer_state(session), ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    session.screenshot(evidence / f'writer-{label}.png')


def check_writer_state(session, evidence, label, expected_text, expected_path, wait_for):
    try:
        wait_for(label, lambda: expected_writer_state(writer_state(session), expected_text, expected_path))
    finally:
        # Evidence is useful for both success and failure; preserve the original exception.
        try:
            capture_writer_state(session, evidence, label)
        except Exception as error:
            print(f'Writer diagnostic capture failed: {type(error).__name__}')


def run_writer_workflow(session, profile, evidence, report, wait_for):
    def text():
        return session.execute('return document.querySelector(arguments[0])?.textContent ?? null;', EDITOR)

    target = profile / 'home' / 'Writer native belge.tko'
    wait_for('blank Writer paragraph', lambda: text() == '')
    editor = session.element(EDITOR)
    session.command('POST', f'/element/{editor}/click', {})
    session.command('POST', f'/element/{editor}/value', {'text': MARKER, 'value': list(MARKER)})
    wait_for('typed Writer text', lambda: text() == MARKER)
    report['checks'].append('writer_native_text_input')
    choose_file(session, SAVE, target, 'save', evidence, wait_for)
    wait_for('Writer file created', target.is_file)
    wait_for('Writer saved path visible', lambda: session.execute(
        'return document.querySelector(".office-titlebar__document")?.textContent ?? "";') == str(target))
    result = verify_document(target, MARKER)
    report['writer_tko'] = result
    shutil.copy2(target, evidence / 'writer-saved.tko')
    session.screenshot(evidence / 'writer-saved.png')
    report['checks'].append('writer_native_tko_save_and_content')
    check_writer_state(session, evidence, 'saved-ui', MARKER, str(target), wait_for)
    report['checks'].append('writer_native_saved_ui_matches_tko')
    session.click(NEW)
    check_writer_state(session, evidence, 'new-document', '', None, wait_for)
    wait_for('new Writer document path cleared', lambda: writer_state(session)['title'] not in (None, str(target)))
    report['checks'].append('writer_native_new_document')
    choose_file(session, OPEN, target, 'open', evidence, wait_for)
    check_writer_state(session, evidence, 'reopened-ui', MARKER, str(target), wait_for)
    if verify_document(target, MARKER) != result:
        raise ValueError('Reopening changed saved Writer package')
    session.screenshot(evidence / 'writer-reopened.png')
    report['checks'].append('writer_native_tko_reopen_unchanged')
