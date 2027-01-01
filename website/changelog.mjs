// What changed in each release, newest first. The website's changelog and the notes on GitHub
// both come from this list. Text may use `code` and [links](https://...).
export default [
  {
    version: "0.7.0",
    date: "2027-01-01",
    title: "Ask in a window",
    new: [
      "Besuch can ask its question in a window. Add `ask = \"window\"` to `~/.config/besuch/settings.toml`. Over SSH, it still asks in the terminal.",
      "With `agent-ask = \"window\"`, Besuch also asks you in a window when a coding agent wants more than its limit. The window shows that an agent asks, and with which arguments. Leave this off if an agent can control your mouse and keyboard.",
      "Scripts can open a window of their own: a board with columns and cards that you move with the mouse or the keyboard. Such a script needs `// allow: window`. The [README](https://github.com/morrow-lang/besuch#open-a-window) has an example.",
      "`ui.grid` draws a table with a frame, and long cells now wrap in every table.",
    ],
  },
  {
    version: "0.6.0",
    date: "2027-01-01",
    title: "See what a script can’t do",
    new: [
      "Besuch now also says what a script can’t do, such as go online, run programs or change files. The line is missing when a script starts other programs, because Besuch cannot limit those.",
      "Choose Run or Don’t run with the arrow keys. Besuch starts on Don’t run. Only critical danger still asks you to type `run`.",
      "Icons, colors and labels show at a glance what a script wants. Each permission has the color of its own danger. Pipes and `NO_COLOR` still get plain text.",
      "`ui.badge` gives your own scripts the same colored labels.",
    ],
    fixed: [
      "In a low terminal, Besuch showed the question as plain text that was hard to read. It now uses one line per permission instead.",
    ],
  },
  {
    version: "0.5.0",
    date: "2027-01-01",
    title: "Scripts for programs with a login",
    new: [
      "Scripts can now use programs such as `gh` that look for your login in the home folder. Add `// allow: env HOME` to the script. A program it starts gets `PATH` and the variables the script may read, and nothing else.",
      "Besuch shows an `env` permission of a script that starts programs, even if its own code never reads the variable. Such a script may ask you once more.",
      "`besuch.agent()` tells a script that a coding agent started it. Some agents run commands in a terminal of their own and can answer a script's question there. Use it to stop when only a person should decide.",
    ],
  },
  {
    version: "0.4.0",
    date: "2026-12-31",
    title: "Connect your coding agents",
    new: [
      "`besuch setup` connects Claude Code, Codex and pi, so they can ask you about a script above the limit for agents. You no longer paste settings.",
      "`besuch setup antigravity` lets Antigravity use the scripts you approved in your own terminal.",
      "The [README](https://github.com/morrow-lang/besuch#coding-agents) explains what `setup` changes for each program, and why Cursor is not on the list.",
    ],
    fixed: [
      "A coding agent can no longer approve a script itself. Some agent programs run commands in a terminal of their own. Besuch 0.3.0 asked its question there, and the agent could answer it. Please update if you use Besuch with agents.",
      "The check for Claude Code stays silent when Cursor runs it, because Cursor may answer the question for you.",
    ],
  },
  {
    version: "0.3.0",
    date: "2026-12-31",
    title: "A limit for coding agents",
    new: [
      "Coding agents such as Claude Code and Codex can run scripts only up to low danger. Above that, Besuch refuses until you approve the script yourself. `--accept` no longer lets an agent approve anything.",
      "Claude Code can show you the danger and the permissions and ask you directly. The [README](https://github.com/morrow-lang/besuch#coding-agents) has the settings.",
      "Change the limit with `agent-limit` in `~/.config/besuch/settings.toml`.",
      "Your approval counts for an agent only until the code changes, also for scripts on your computer.",
      "For an agent, optional access starts switched off, and `besuch build` follows the same limit.",
    ],
  },
  {
    version: "0.2.0",
    date: "2026-12-31",
    title: "Questions, live screens and run times",
    new: [
      "Ask people something from a script: `ui.choose`, `ui.choose_many`, `ui.confirm` and `ui.ask`. Typing searches a list. The script only gets the answer.",
      "Build live screens with `ui.draw` and `ui.key`. The examples have a small [file browser](https://github.com/morrow-lang/besuch/blob/main/examples/browse.mr).",
      "Use new text blocks: panels, blocks side by side, trees, bar charts, sparklines, steps, lists, paragraphs and colored diffs. The [gallery](https://github.com/morrow-lang/besuch/blob/main/examples/gallery.mr) shows them all.",
      "See how long a script usually takes on your computer. After three runs, Besuch also tells you when one takes much longer.",
      "Print time, memory and used work limit after a run with `besuch run --stats`.",
      "Get the permissions and the rating as JSON with `besuch show --json`. `show` also takes the script's arguments, so the rating matches the files you name.",
    ],
    fixed: [
      "A new version of Besuch no longer makes unchanged GitHub scripts ask again. After this update, scripts that use Besuch's own modules ask one last time.",
      "Tables keep their columns with Chinese, Japanese and other wide characters.",
      "The temporary folder `/var/tmp` no longer rates as a system folder.",
      "GitHub shows the MIT license.",
    ],
  },
  {
    version: "0.1.0",
    date: "2026-12-30",
    title: "First release",
    new: [
      "Run a script from GitHub, a folder or a file with `besuch run`. Every file of a GitHub script comes from one fixed commit.",
      "See what a script wants before it starts: which files, variables and programs, with the line in the code that uses them.",
      "Get a danger rating from harmless to critical, with the worst thing that could happen.",
      "Switch off any part of a script. The script gets an ordinary error for that part and can go on.",
      "Authors can mark access as optional and explain why they ask for it.",
      "Turn a script into one executable with `besuch build`. Its access is fixed for good.",
      "Make tables, bars and help screens in your own scripts with the `ui` module.",
      "Install Besuch on Linux and macOS with Homebrew, on Omarchy and Arch Linux with pacman, or with Nix.",
    ],
  },
];
