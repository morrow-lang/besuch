// What changed in each release, newest first. The website's changelog and the notes on GitHub
// both come from this list. Text may use `code` and [links](https://...).
export default [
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
