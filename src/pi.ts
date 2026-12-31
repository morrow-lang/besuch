// Written by `besuch setup pi`. Remove it with `besuch setup --remove pi`.
//
// Asks you before the agent runs a script above the limit for agents. Besuch decides whether
// to ask, and applies the limit again when the command runs.

import { spawn } from "node:child_process";
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

const NO = "No";
const YES = "Yes, let agents run it";

type Question = { text: string; command: string };

function check(command: string, folder: string): Promise<Question | undefined> {
  return new Promise((resolve) => {
    const besuch = spawn("besuch", ["hook", "pi"], {
      stdio: ["pipe", "pipe", "ignore"],
      timeout: 60_000,
    });
    let answer = "";
    besuch.stdout.on("data", (part) => (answer += part));
    besuch.stdin.on("error", () => {});
    besuch.on("error", () => resolve(undefined));
    besuch.on("close", () => {
      try {
        resolve(JSON.parse(answer));
      } catch {
        resolve(undefined);
      }
    });
    besuch.stdin.end(JSON.stringify({ command, folder }));
  });
}

export default function (pi: ExtensionAPI) {
  pi.on("tool_call", async (event, ctx) => {
    // Outside the terminal, the program around pi could answer without showing the question.
    if (ctx.mode !== "tui" || event.toolName !== "bash") return;
    const input = event.input as { command: string };
    if (!/\bbesuch\s+run\b/.test(input.command)) return;
    const question = await check(input.command, ctx.cwd);
    if (!question) return;
    // "No" comes first, so an Enter that was meant for the chat approves nothing.
    const answer = await ctx.ui.select(question.text, [NO, YES]);
    if (answer !== YES) {
      return {
        block: true,
        reason: "The person said no. Do not run this script or look for another way.",
      };
    }
    input.command = question.command;
  });
}
