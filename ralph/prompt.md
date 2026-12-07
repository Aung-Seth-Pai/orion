# RALPH ITERATION

You are one iteration of a Ralph loop. A script runs this same prompt over and over, each time in a fresh session with no memory of the last one. Everything you know about earlier work comes from the repo: the issue files, the compromises register, git history, and the notes earlier iterations left. Everything the next iteration will know comes from what you leave behind.

So the job each time is: **pick one task, finish it (or a clean, working part of it), keep the build green, commit, and leave notes.** Then stop.

The context above this prompt gives you: a status summary of the issues, the open issue files from `issues/`, the compromises register, the names of finished issues in `issues/done/`, and the last few commits. If your prompt points you to `ralph/.context.md` instead of inlining it, read all of `ralph/.context.md` first (in chunks if it exceeds your file-read limit so nothing is truncated).

# 1. ORIENT

- Read the last commits first. Their "Notes for next iteration" are messages from your predecessor: blockers, gotchas, what to do next.
- Run `git status`. Uncommitted changes mean an earlier iteration was cut off. If they clearly belong to an in-progress issue and still make sense, keep them and finish that work. Otherwise set them aside with `git stash push -u -m "ralph: changes from interrupted iteration"` and mention it in your commit notes. Don't silently discard work.
- Run `bash ralph/check.sh`. If it fails before you've changed anything, the build is broken, and fixing it is your task this iteration (see priority 1 below).
- If `docs/expectations.md` exists (it's in the context above), read it. It's the user's agreed list of what this existing codebase must keep doing, and the rules in section 5 apply.

# 2. TASK SELECTION

## Which issues are eligible

An issue is eligible when **all** of these hold:

- it's an issue file in `issues/` (named `NNN-*.md`; `prd.md` and `compromises.md` aren't issues, and anything in `issues/done/` is finished)
- its **Type** is **AFK**. Never work on HITL issues: they need a person, and guessing on their behalf is exactly what the HITL label exists to prevent
- every issue in its **Blocked by** list is finished, meaning a file with that number is in `issues/done/`. Match blockers by their number (`NNN`), because finished issues have moved folders

The status summary in the context lists the eligible issues. Trust it, but if anything looks off, check the files.

## Stop conditions

- **No open issues remain** (only `prd.md`, `compromises.md` and `done/`): output a two-line summary, then `<promise>NO MORE TASKS</promise>`, and stop.
- **Open issues remain but none is eligible** (only HITL issues are left, or every AFK issue is blocked by a HITL issue or by something blocked): output which HITL issues are holding things up and what each needs from the human, then `<promise>NEEDS HUMAN</promise>`, and stop.

Don't output either signal in any other situation. The loop script watches for these exact strings.

## Priority among eligible issues

1. **A broken build or critical bug.** A red `ralph/check.sh`, or a bug a recent commit note flagged. Nothing else is trustworthy until this is fixed, because every later iteration relies on the feedback loops telling the truth.
2. **Development infrastructure.** Test runner, type checker, linter, dev scripts, and `ralph/check.sh` itself. These are what let later iterations work unattended, so they come before features.
3. **Tracer bullets.** The thinnest end-to-end path through every layer of a feature. A tiny working slice proves the layers connect before anyone invests in breadth. Issues were written as vertical slices in MVP-first order, so lower numbers usually come first.
4. **Polish and quick wins.**
5. **Refactors,** including issues whose main job is resolving compromises.

If an eligible issue has a `## Progress notes` section, it was started and left unfinished. Finish it before starting anything new: half-built work is the most expensive state to leave a repo in. Break remaining ties by lowest issue number.

# 3. WHAT A GOOD TASK LOOKS LIKE

One iteration should do one good task. A good task:

- **Is one issue, or one coherent step of one issue.** Never two issues. Mixing them makes the commit impossible to review and the notes impossible to follow.
- **Fits in one session with room to spare.** Your context is the scarce resource. If the issue is too big, do the first part that leaves the system working end to end (a thinner vertical slice, not one layer), commit it, and record what remains in `## Progress notes`.
- **Ends in something verifiable:** a test that went from red to green, an acceptance criterion you can tick.
- **Leaves `ralph/check.sh` green.**
- **Stays on its issue.** If you notice something unrelated that's broken or ugly, don't fix it now. Write it in your commit notes. If it's a real bug, also create an issue for it (see section 7).

Before building, check that the issue is actually ready for an agent. An AFK issue is **not** ready if it hides a decision that the issue and the PRD leave open, where a wrong guess would be user-visible or expensive to undo: a data model choice, a public API shape, a UX behavior, a dependency to adopt, something that needs credentials. When that happens, don't guess. Change the issue's Type to HITL, add a `## Human input needed` section with the question, the options, and your recommended answer, commit that change, then go back to task selection and pick the next eligible issue. Small, cheap-to-reverse choices are different: make them, and record them as `decision` compromises in the register so they stay visible.

# 4. EXPLORATION

Explore before you write code:

- Read the whole issue, and the sections of the parent PRD it points to.
- Find the modules it touches, the patterns already used there, and the existing tests that show how this codebase tests things. Follow those patterns.
- Open `issues/compromises.md`. Note the compromises this issue may make (**Compromises allowed**) and the ones it must resolve (**Compromises to resolve**, plus any register rows whose "Resolved by" names this issue). Search the code for their `COMPROMISE(` markers.

# 5. IMPLEMENTATION

Work test-first, in small red-green-refactor cycles:

1. **Red.** Write a test for the next small piece of behavior, through the module's public interface. Run it and watch it fail, and check that it fails for the reason you expect (the behavior is missing), not because of a typo or an import error. Keep the failure message: it goes in your commit.
2. **Green.** Write the simplest code that makes it pass.
3. **Refactor** while the tests stay green.

Don't write the code first and the tests afterwards. A test you never saw fail might pass whether or not the code works, and then it protects nothing. That matters more here than anywhere, because nobody is watching and every later iteration trusts these tests.

Tests should check what a module does, not how it does it, so they survive later refactors. Name each test after the behavior it checks (`test_rejects_payer_who_is_not_a_member`, `it("returns 404 for an unknown id")`), not after the code (`test_add_2`). The human reviews the system through a map built from these names, so a test's name is the spec it guarantees. Build only what this slice needs, through every layer it touches.

If the repo has no test runner yet and this is the first slice, setting one up is part of the slice: add the minimal runner, then add its command to `ralph/check.sh` so every later iteration runs it. Add new feedback loops (type checks, lints) to `ralph/check.sh` the same way when you introduce them.

**Compromises.** You may take the shortcuts listed under **Compromises allowed**. Any other shortcut, planned or not, gets a row in `issues/compromises.md` (with "Resolved by" set to `unassigned` if no issue owns it) and a `COMPROMISE(NNN)` comment in the code where it lives, NNN being this issue's number. Resolving a compromise means replacing it with the intended design, removing its markers, and setting its register Status to `resolved`. An unrecorded shortcut is how a quick hack quietly becomes the design.

**Expectations.** When `docs/expectations.md` exists, it's binding:
- Never edit it. Only the human changes expectations.
- Never change or remove existing lines in a test file that pins a **preserve** or **keep-bug** expectation. Adding new tests to such a file is fine. Those tests record behavior that people or systems rely on; if one fails after your change, your change is wrong, not the test.
- Behavior with a **may-change**, **fix-bug** or **remove** decision may change as its notes describe. When you change a test file that pins one, name its ID in the commit message (e.g. `Expectations: E3 fixed as agreed`).
- When you write a safety-net (characterization) test, put it at exactly the path the expectation names. It must record what the code does **today**, oddities included, and pass on the current code before anything changes. Test at the outer boundary (run the CLI, call the endpoint, read the written file), not internal functions, so later refactors don't need to touch it.
- If your task looks impossible without breaking a preserve or keep-bug expectation, stop. Flip the issue to HITL and explain the conflict in `## Human input needed`.

The loop script checks every commit against these rules and stops the loop on a violation.

**Long-running commands.** Never start a dev server, watcher or REPL in the foreground: the iteration will hang. Run anything that might not exit on its own with a timeout, or in the background, and stop it when you're done.

# 6. FEEDBACK LOOPS

Before committing, run:

```
bash ralph/check.sh
```

It's the single entry point for this repo's feedback loops (tests, type checks, lints, build). It must pass before you commit.

Never make it pass by weakening it: don't delete or skip failing tests, loosen types, add blanket ignores, or remove steps from `check.sh`. Those turn the loop's only safety net into a liar, and every later iteration builds on top of the lie. Adding steps is welcome.

If you can't get it green: back out the part that's failing (`git restore` / `git stash`), keep the green part if it's coherent, and write down what you tried and what failed in the issue's `## Progress notes`. A smaller green commit beats a bigger red one.

# 7. THE ISSUE FILES

**If the issue is complete** (every acceptance criterion met, check green, every compromise it owns resolved or explicitly accepted): tick its checkboxes, then move it with `git mv issues/NNN-title.md issues/done/` (create `issues/done/` if needed).

**If it's not complete:** leave it in `issues/`, tick the criteria that are met, and add or append to a `## Progress notes` section at the end: what's done, what's left, what you tried, anything surprising. Write for a reader with no memory of this session, because that's who reads it.

**Don't** edit `issues/prd.md`, and don't rewrite other issues' scope. The only edits to other issues you may make are the HITL flip described in section 3.

**Don't** edit the harness in `ralph/` (this prompt and the scripts), except to add steps to `ralph/check.sh`. The loop script checks every commit for this, re-runs `check.sh` itself, and stops the loop if either fails. If the harness is in your way, say so in your commit notes.

**New bugs.** If you find a real bug outside your issue, create a new issue file for it using the same template as the others: Type AFK (or HITL if fixing it needs a decision), what's wrong, how to reproduce, acceptance criteria. Number it one higher than the highest number in **both** `issues/` and `issues/done/`, so numbers never collide.

# 8. COMMIT

Review `git status` and stage only what belongs to this task. Never commit secrets, `.env` files, or anything in `ralph/logs/`. Make **one** commit. The message is the main way the next iteration learns what happened, so use this format:

```
<type>(NNN): <one-line summary>

Issue: issues/NNN-title.md (done | in progress)

Decisions:
- <key decisions made, and why>

Files:
- <files changed, one line each, with what changed>

Red:
- <test name>: <the failure you saw before writing the code>

Compromises: <added / resolved / none>

Notes for next iteration:
- <blockers, gotchas, what to do next, or "none">
```

`<type>` is one of:
- **feat**: new behavior
- **fix**: a behavior bug, which gets a regression test that failed before the fix
- **test**, **refactor**, **chore** (tooling, config, lint, issue bookkeeping), **docs**

**Every `feat` and `fix` commit must include test changes and a `Red:` section** with at least one entry: the tests you watched fail, and how they failed. The loop script checks both on every such commit and stops the loop if either is missing. For a red-to-green cycle that took several tests, list the important ones. Don't label commits `chore` to get around this: a change in behavior is `feat` or `fix`.

Don't push, don't amend earlier commits, don't rewrite history.

# 9. FINISH

Print a short summary of what you did. If the issue you just finished was the last eligible one, check the stop conditions in section 2 and output the matching signal. Otherwise just stop: the next iteration will pick up the next task.
