# Dosya Yolu: REPO_ROOT/tools/writer_native_workflow.py
# Amac: Writer native dosya secicisi ile TKO save/open kabul testi
# Modul - FileType: Test - Python
# Version: 0.1.2
# Aciklama: WebDriver ribbon ve X11 GTK dialogu, gercek dosya ve UI kaniti
# Bagimli Oldugu Katman: CI -> Native WebView -> Writer

from concurrent.futures import ThreadPoolExecutor
import re
import shutil
import subprocess
import time

from writer_tko_evidence import verify_document

EDITOR = '.writer-paragraph[contenteditable="true"]'
SAVE = 'button[aria-keyshortcuts="Control+S Meta+S"]'
NEW = 'button[aria-keyshortcuts="Control+N Meta+N"]'
OPEN = 'button[aria-keyshortcuts="Control+O Meta+O"]'
MARKER = 'Turkuaz Office belge: ğüşİöç'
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


def enter_path(dialog, parent, path, mode):
    if mode not in ('save', 'open'):
        raise ValueError('Unsupported native chooser mode')

    def send(*args):
        if (dialog not in visible_windows() or
                transient_owner(command('xprop', '-id', str(dialog), 'WM_TRANSIENT_FOR')) != parent or
                int(command('xdotool', 'getwindowfocus').strip()) != dialog):
            raise ValueError('Native chooser ownership or focus changed')
        command('xdotool', *args)

    # GTK Save: navigate to the isolated HOME, then enter only a basename.
    # Open: use the location prompt with the exact absolute path.
    if mode == 'save':
        send('key', '--clearmodifiers', 'alt+Home')
        time.sleep(1)  # Allow the asynchronous GTK folder transition to settle.
        send('key', '--clearmodifiers', 'alt+n')
    else:
        send('key', '--clearmodifiers', 'ctrl+l')
    send('key', '--clearmodifiers', 'ctrl+a')
    send('type', '--clearmodifiers', '--delay', '30', '--', path.name if mode == 'save' else str(path))
    send('key', '--clearmodifiers', 'alt+s' if mode == 'save' else 'Return')


def chooser_closed(dialog, parent, previous):
    windows = visible_windows()
    for window in sorted(windows - previous - {dialog}):
        owner = transient_owner(command('xprop', '-id', str(window), 'WM_TRANSIENT_FOR'))
        if owner in (dialog, parent):
            raise ValueError('Unexpected modal window during native chooser operation')
    return dialog not in windows


def select_native_file(previous, parent, path, mode, evidence, wait_for):
    # Only send keys to a new visible dialog explicitly owned by the Office window.
    dialog = wait_for('owned GTK file chooser', lambda: owned_dialog(
        visible_windows(), previous, parent,
        lambda window: command('xprop', '-id', str(window), 'WM_TRANSIENT_FOR')))
    log = evidence / f'writer-{mode}-dialog.txt'
    log.write_text(command('xprop', '-id', str(dialog), 'WM_NAME', 'WM_TRANSIENT_FOR'), encoding='utf-8')
    try:
        command('xdotool', 'windowfocus', '--sync', str(dialog))
        enter_path(dialog, parent, path, mode)
        wait_for('native chooser closed', lambda: chooser_closed(dialog, parent, previous))
    except Exception:
        # Capture the isolated display before cleanup; never dismiss an unknown alert.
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
    with ThreadPoolExecutor(max_workers=1) as pool:
        chooser = pool.submit(select_native_file, previous, parents[0], path, mode, evidence, wait_for)
        session.click(selector)
        chooser.result(timeout=45)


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
    session.click(NEW)
    wait_for('new blank Writer document', lambda: text() == '')
    report['checks'].append('writer_native_new_document')
    choose_file(session, OPEN, target, 'open', evidence, wait_for)
    wait_for('reopened Writer text', lambda: text() == MARKER)
    wait_for('reopened Writer path', lambda: session.execute(
        'return document.querySelector(".office-titlebar__document")?.textContent ?? "";') == str(target))
    if verify_document(target, MARKER) != result:
        raise ValueError('Reopening changed saved Writer package')
    session.screenshot(evidence / 'writer-reopened.png')
    report['checks'].append('writer_native_tko_reopen_unchanged')
