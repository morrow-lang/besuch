// What changed in each release, newest first. The website's changelog and the notes on GitHub
// both come from this list. Text may use `code` and [links](https://...).
export default [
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
