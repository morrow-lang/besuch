"""Run without arguments to update the dark fixtures. Use --light NAME to preview."""
import argparse
from pathlib import Path
import re
import unicodedata

# Ink, detail, action, caution, danger
DARK = "e8edf4 a1afc2 61daca f5bf63 ff897f".split()
LIGHT = "172133 505d71 006960 875000 af2726".split()
INDEX = [[255, 146, 80, 222, 210], [234, 240, 23, 94, 124]]
ANSI = [[97, 37, 96, 93, 91], [30, 30, 34, 30, 31]]
XTERM = {97:'ffffff', 37:'e5e5e5', 96:'00ffff', 93:'ffff00', 91:'ff0000',
         30:'000000', 34:'0000ee', 31:'cd0000'}


def rgb(value):
    return bytes.fromhex(value)


def indexed(n):
    if n >= 232:
        return bytes([8 + 10 * (n - 232)] * 3)
    return bytes([0, 95, 135, 175, 215, 255][(n - 16) // k % 6] for k in (36, 6, 1))


def luminance(color):
    def linear(c):
        return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
    return sum(w * linear(c / 255) for w, c in zip((.2126, .7152, .0722), color))


def check():
    for i, bg in enumerate(['10151c', 'ffffff']):
        for palette in (map(rgb, [DARK, LIGHT][i]), map(indexed, INDEX[i]),
                        (rgb(XTERM[n]) for n in ANSI[i])):
            ratios = []
            for color in palette:
                a, b = sorted([luminance(rgb(bg)), luminance(color)])
                ratios.append((b + .05) / (a + .05))
            print(bg, *(f'{x:.2f}' for x in ratios))
            assert min(ratios) >= 4.5


def fixtures():
    pages = {}
    origin = 'github.com/linnea/fieldnotes/report.mr'
    rev = 'a819dada78'
    title = f'  *besuch*  {origin}~@{rev}~'
    medium = ['  ?■■■□□  Medium?       It can read files you name on the command line.',
              '         *Worst case*   It could print private text from those files.']
    high = ['  !■■■■□  High!         Git can run commands with your account’s access.',
            '         *Worst case*   A command could send your files to someone else.']
    keys = '  +↑↓+ move    +Space+ toggle    +y+ run    +Esc+ cancel'
    confirm = '  +↑↓+ move    +Space+ toggle    +Esc+ cancel'
    read = ['    *on *   Read files     files named on the command line',
            '          ~Author  “it counts lines in these files”~']
    git = ['  +›+ ~off~   Run program    "git"  ~optional~',
           '          ~Author  “it shows who changed each file”~']

    def rows(lines, locations):
        for i, loc in enumerate(locations):
            line = lines[i * 2]
            lines[i * 2] += ' ' * (76 - len(clean(line)) - len(loc)) + f'~{loc}~'
        return lines

    rules = rows(read + git, ['report.mr:12', 'report.mr:31'])
    pages['medium'] = [title, '', *rules, '', *medium, '', keys]
    enabled = [s.replace('~off~', '*on *') for s in rules]
    pages['high'] = [title, '', *enabled, '', *high, '', confirm,
                     '  Type *run* and press *Enter* to allow this.  +›+']
    pages['harmless'] = ['  ~besuch  ./hello.mr  ·  Harmless  ·  It can only print. Worst case, clutter.~']
    pages['critical'] = [
        '  *besuch*  github.com/linnea/dotfiles/restore.mr~@3f098c147e~', '',
        *rows(['  +›+ *on *   Change files   *any file*',
               '          ~Author  “it restores your settings”~'], ['restore.mr:47']), '',
        '  !■■■■■  Critical!     It can overwrite any file you can change.',
        '         *Worst case*   It could take over your account at login.',
        '', confirm, '  Type *run* and press *Enter* to allow this.  +›+']
    pages['update'] = [
        title.replace(rev, '4c51d2eae0'),
        '          ~Updated from a819dada78~    ?1 new permission?', '',
        *rows(['  +›+ *on *   Read variable  "LANG"  ?NEW?',
               '          ~Author  “it picks your language”~'], ['report.mr:9']),
        *[s.replace('+›+', ' ') for s in rules], '', *medium, '', keys]
    pages['refused'] = [
        '  !Refused!  ./report.mr can read an undeclared environment variable.', '',
        '  ~report.mr:9~    Read variable  "LANG"', '',
        '  No code ran. Remove the call or declare ~"// allow: env LANG"~.']
    pages['show'] = [title, '', '  *Permissions*  ~Script defaults~', '',
                     *[s.replace('+›+', ' ') for s in rules], '', *medium, '',
                     '  ~Source hash~', '  2bf7ec63098e236da2160c892dd547b3a807ad1d565fe03aa215e64752db3d84']
    pages['build'] = ['  *Built*  ./bin/report  ~1,824 KB~', f'  ~From   {origin}@{rev}~',
                      '', '  *Fixed permissions*', *rules[:2], '', *medium]
    pages['help'] = [
        '  *besuch*  Check what a Morrow script can do before it runs.', '',
        '  *Commands*',
        '    +besuch run+ <script> [args...]    Run with the access you choose',
        '    +besuch show+ <script or app>      Inspect permissions without running',
        '    +besuch build+ -o <file> <script>  Make one executable with fixed access',
        '', '  *Examples*', '    besuch show github.com/linnea/fieldnotes/report.mr@v1.2',
        '    besuch run ./report.mr README.md src/main.mr',
        '    besuch build -o ./bin/report ./report.mr', '',
        '  Use a file, a folder containing main.mr or a GitHub address.', '',
        '  +-h+, +--help+     Show help', '  +-V+, +--version+  Print the version']
    pages['error'] = ['  !Error!  Cannot build ./bin/report. A different file exists there.',
                      '         Choose another name with +-o+, for example +-o ./bin/report-v2+.']
    pages['blocked'] = [
        '  *Running*  ./report.mr  ~Read files on · Run program "git" off~', '',
        '  ?Blocked?  Run program "git"  ~report.mr:31~',
        '           Besuch returned an error to the script.', '',
        '  ~Output~', 'README.md      84 lines    author unknown', 'src/main.mr   216 lines    author unknown']
    pages['kit'] = ['  *Line report*  ~2 files~', '',
                    '  ~File~           ~Lines~  ~Last changed by~',
                    '  README.md         84  Anika Müller',
                    '  src/main.mr      216  Sam Chen', '',
                    '  *Total*            300',
                    '  *Largest file*     src/main.mr', '',
                    '  *━━━━━━━━━━━━━━*~──────~  72% of lines in src/main.mr', '',
                    '  ?Note?  Excludes blank lines.']
    pages['low'] = ['  *besuch*  ./today.mr', '',
                    *rows(['  +›+ *on *   See current time', '          ~Author  “it dates the report”~'], ['today.mr:5']),
                    '', '  *■■□□□  Low*          It can see the current time.',
                    '         *Worst case*   It could reveal when you ran it.', '', keys]
    pages['version'] = ['besuch 0.0.1']
    return pages


SPAN = re.compile(r'([*~+?!])([^*~+?!]+)\1')


def clean(line):
    return SPAN.sub(r'\2', line)


def render(lines, light):
    def span(m):
        i = '*~+?!'.index(m[1])
        channels = ';'.join(map(str, rgb((LIGHT if light else DARK)[i])))
        weight = '' if i == 1 else '1;'
        return f'\033[{weight}38;2;{channels}m{m[2]}\033[0m'
    for line in lines:
        assert len(clean(line)) < 80 and all(unicodedata.east_asian_width(c)
                                              not in 'WF' for c in clean(line)), line
    return ''.join(SPAN.sub(span, line) + '\n' for line in lines)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--light', action='store_true')
    parser.add_argument('--contrast', action='store_true')
    parser.add_argument('name', nargs='?', choices=fixtures())
    args = parser.parse_args()
    if args.contrast:
        check()
    elif args.name:
        print(render(fixtures()[args.name], args.light), end='')
    else:
        for name, lines in fixtures().items():
            Path(__file__).with_name(name + '.ans').write_text(render(lines, args.light), encoding='utf8')
