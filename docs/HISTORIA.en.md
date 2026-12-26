# The story of Quark Notes

Back to the [README](../README.en.md)

How the app was made, step by step: the problem at each stage, the paths that existed, what
was chosen and why. The sources are the [CHANGELOG](../CHANGELOG.en.md), the
[maturity plan](PLANO-DE-MATURIDADE.md) and the [threat model](MODELO-DE-AMEACAS.md) (both
in Portuguese). When the reason for a decision was not written down at the time, only the
decision appears here.

## Contents

- [How the work was split](#how-the-work-was-split)
- [1. The foundation](#1-the-foundation)
- [2. The plan](#2-the-plan)
- [3. The AI that stays home](#3-the-ai-that-stays-home)
- [4. The scientific library](#4-the-scientific-library)
- [5. The encryption audit](#5-the-encryption-audit)
- [6. The defense against files](#6-the-defense-against-files)
- [7. Daily life and the note types](#7-daily-life-and-the-note-types)
- [8. From the reference to the thesis](#8-from-the-reference-to-the-thesis)
- [9. Links, graph and website](#9-links-graph-and-website)
- [10. New models, meetings and compliance](#10-new-models-meetings-and-compliance)
- [11. The app in the user's hands](#11-the-app-in-the-users-hands)
- [What the mistakes taught us](#what-the-mistakes-taught-us)
- [What is still open](#what-is-still-open)

## How the work was split

One person maintains the project and works with an AI, Claude Code. It is the relationship
between the owner of a building site and the master builder: one knows what the house is
for, the other knows how to raise a wall, and no wall counts as finished without the plumb line.

| Who | What they do | Recorded examples |
|---|---|---|
| **The person** | Defines what goes in and in what order, chooses between paths, approves dependencies, authorizes merges and publishes | Asked for the defense against files and the academic phases (Dec 2) and the one for meetings and compliance (Dec 14); left MedGemma out because of its license; paused the server on the VPS (Dec 24) |
| **The AI** | Researches, writes plans, code, tests and documents, and audits its own work | The threat model listed thirteen findings in code that already existed |
| **The machines** | Repeat the checks without getting tired | The gate, tests on Postgres and pgrust, real models, three scanners, fuzzing |
| **An automatic reviewer** | Reads each change with other eyes | CodeRabbit commented on the pull requests; the CHANGELOG tells what it found and what was done about it |

Four rules held from start to finish:

1. **Every fix has a test that fails without it.** In several reviews, the fix was undone on purpose to watch the test fail.
2. **Nothing goes in without passing the gate** (`scripts/check.sh`), and a test is never switched off so that it passes.
3. **A new dependency only with approval**, its license checked and, as a rule, published for more than two weeks, so a tampered version has time to be discovered.
4. **Every version opens in plain language**: what changed for the person using it, before the file names.

## 1. The foundation

*November 30, 2026 · v0.1 to v0.2.7*

v0.1 already had the encrypted vault, the document engine, the infinite canvas and the sync
in which the server reads nothing.

- **The engine in a separate process.** Quarkdown rewritten in Rust is under the GPL, and the app is proprietary. The engine became a program of its own that talks through messages, like an editor that calls `git` without becoming GPL.
- **v0.1 ended with an honest list of what was missing**, and v0.2 solved almost all of it. The main point: whoever was removed from a note kept reading what came next. Since then, removing someone changes the note's key.
- **What was turned down:** the OPAQUE protocol, for logging in with a password. Devices already sign in with an identity of their own and no password reaches the server, so it would have had no job.
- **Attacking our own app early.** v0.2.4 brought 32 attack tests, and the scanners started running on every pull request. The first full scan and the automatic review found six points (v0.2.5). One of them: behind a proxy, the server read an address field the client itself could write, which was a way around the login limits.

## 2. The plan

*November 30, 2026 · v0.2.8*

There was a lot to do and no order. The [maturity plan](PLANO-DE-MATURIDADE.md) split the
path into phases with one condition: if the work stopped at any of them, the app would
already be better than before. It started with nine phases and now has 21, from 0 to 20. The
new ones came in along the way, each with a goal, deliverables, risks and a "ready when".

## 3. The AI that stays home

*November 30 to December 2, 2026 · v0.3.0 to v0.8.0*

| Problem | Paths | Choice and reason |
|---|---|---|
| Finding a note by its meaning | ONNX with a C extension in the database, or a model in pure Rust with an ordinary table | Pure Rust (candle). The project forbids `unsafe` code and C extensions, and comparing the vectors one by one takes a few milliseconds in a personal vault |
| Answering questions without making things up | An agent that decides what to read, or a fixed order | Fixed order: search first, answer after, with citations. It is easy to check and suits small models |
| Running the model without opening a port | A local network port, or a private channel of the system | `llama-server` in a separate process, through a socket in a private folder |
| Remembering between conversations | A memory library, or the vault itself | The vault, which already stores, encrypts and syncs. Another library would bring more files to protect |
| Letting the model touch the canvas | Give it direct access, or only proposals | The model writes a request, the core checks each line and everything goes in together: one Ctrl+Z undoes it |
| Using a cloud model | A ready-made library, with about 25 new packages, or plain HTTP | Plain HTTP, with the client that already downloaded the models. Only with the person's own key, and off at first |

In the same period, the interface moved from MUI to Material Web (v0.4.1 and v0.4.2), the
official Material 3 library. The risk was written down: it is in maintenance mode, waiting
for new maintainers. If it stops, the plan is to copy the components the app uses into the
project.

## 4. The scientific library

*December 2, 2026 · v0.9.0 to v0.9.17*

Papers got a record, a cover, a structured summary and a folder with a table. The rule was to
show where each piece of data comes from and to go online only with permission, because wrong
metadata misleads more than missing metadata. It was also when the README became a showcase
and the notes for each version moved to the CHANGELOG (v0.9.17).

## 5. The encryption audit

*December 3 to 6, 2026 · v0.9.18 to v0.9.57*

Each earlier phase had opened a new way for data to leave the device. The audit began with a
document, not with code: the [threat model](MODELO-DE-AMEACAS.md) (in Portuguese), with who
could attack, what each one sees, and thirteen findings.

- **The reader who could write.** Readers and editors received the same key, and only the server stopped a reader from writing. Now each edit is signed by whoever wrote it (v0.9.24).
- **Deleting that did not delete.** "Delete forever" left encrypted copies on the server. It now deletes them there too (v0.9.45).
- **Changing the account's keys.** If the master key leaked, changing the password would not help. The complete change, with 24 new words, came in six stages (v0.9.25 to v0.9.30).
- **Preparing for the quantum computer.** An envelope copied today could be opened in the future. Invites and signatures now combine the current method with a post-quantum one (v0.9.48 to v0.9.55). The person chose the firmest option, switching right away, and asked to close the remaining gap as well (v0.9.56).
- **Tests that attack by themselves.** Thousands of broken inputs (v0.9.42) and a fuzzer that learns from each attempt (v0.9.44). The first ones found a real point in a key change.
- **Watching over quality.** In v0.9.31 there were 5,696 repeated lines and 1,040 functions without a comment. It became a rule that these numbers can only go down, and that new code adds to neither.

## 6. The defense against files

*December 6 and 7, 2026 · v0.9.58 to v0.9.67*

A server that does not read the content cannot look for viruses in it either. The answer was
a rule: **the server never interprets a file**, it only stores and relays. The inspection
happens on the device, where PDFs are read by a separate process, locked down by the system
on Linux. Quotas, cleaning of orphaned files, an optional check with the computer's own
antivirus and an [incident runbook](ROTEIRO-DE-INCIDENTE.md) (in Portuguese) came in too.

## 7. Daily life and the note types

*December 7 to 11, 2026 · v0.9.68 to v0.9.81*

- **Clean room.** The inspiration for the planner, OpenTodo, is AGPL: copying a passage would force the whole app open under the same license. So a [specification of our own](PLANEJADOR.md) (in Portuguese) came first, and the code was written from it, without the original open beside it.
- **Each note in its own shape.** Table, mind map, dashboard, code and Mermaid. Changes are saved cell by cell, idea by idea or block by block, so two devices can work on different parts at the same time without one erasing the other's work. If both change the same cell, one of the values stays.
- **The glass.** The project's owner asked for an evaluation of glisse, a glass effect library. It brings components with their own style, which would clash with Material Web's, so the effect was made with the CSS the app already had, only on floating surfaces (v0.9.81).

## 8. From the reference to the thesis

*December 11 to 14, 2026 · v0.9.80 to v0.9.98*

| Problem | Choice and reason |
|---|---|
| The available ABNT style describes the 2002 standard | A style of our own on top of `hayagriva`, checked against the examples in the current standards |
| Reading PDFs inside the app | PDF.js, loaded only when the first PDF is opened |
| When to review each highlight | FSRS, which works out the interval and, with enough answers, adjusts to the person's memory |
| Laying out the thesis in the standard's format | Typst for the PDF, because the Quarkdown engine does not paginate in that format; the DOCX is written by the app itself |
| Two reviewers deciding without influencing each other | Blind screening, with agreement measured by Cohen's kappa |

Each new library was approved before going in: `hayagriva` on December 11, PDF.js on December
12, FSRS and Typst on December 13.

## 9. Links, graph and website

*December 14 and 15, 2026 · v0.9.99 to v0.10.5*

- **The link stores only the note's code.** Renaming breaks nothing, and sharing one note does not give away the titles of the others.
- **Publishing began with a written evaluation.** It compared three paths ([the document](PUBLICACAO-NA-WEB.md), in Portuguese). Exporting a website won: it is free and does not depend on a server. Publishing by link was left for a paid cloud version, after a legal review.

## 10. New models, meetings and compliance

*December 15 to 22, 2026 · v0.10.6 to v0.10.31*

- **Measuring chose the model.** 50 questions with no network, on the same machine with 4 cores and 16 GB:

  | Model | Correct | Average time |
  |---|---|---|
  | Gemma 4 E4B | 50 of 50 | 16.0 s |
  | Qwen3-4B | 49 of 50 | 19.5 s |
  | Gemma 4 E2B | 50 of 50 | 6.0 s |

  E4B became the default for 16 GB, and E2B the suggestion for 8 GB. "Correct" here means citing the right note or saying the answer is not in the notes; the text of the answer was not graded.
- **Dictation from anywhere.** In another app, the text goes to the clipboard, instead of Quark Notes simulating the keyboard.
- **Meetings.** The ideas come from Meetily and OpenWhispr, without using the code. The sound can be erased on the deadline you choose.
- **Compliance without a stamp.** Sensitive notes, the access diary, exporting everything and deleting the account are linked to the standards in [Compliance](CONFORMIDADE.md) (in Portuguese). This is not certification, which depends on an outside auditor.

## 11. The app in the user's hands

*December 22 to 26, 2026 · v0.10.32 to v0.11.7*

- **Using it for real.** When the installed app was opened, Mermaid failed, even though it passed the tests (v0.10.32). An end-to-end test later brought a list of fixes (v0.10.34).
- **No VPS, for now.** On December 24 the project's owner decided that the app runs only on each person's computer. The server stays in the repository, for anyone who wants to run their own.
- **A face of its own.** The brand and the opening, with a black hole, a magic book and six symbols (v0.10.35).
- **Installers and signed updates (v0.11.0).** Whoever controls the signing key controls what enters everyone's computer. So the work was split in three: the job that compiles does not see the key, the one that signs does not compile, and the one that publishes does not have the key. Publishing is a person's click.
- **Feedback from use (v0.11.1).** The screening did not show the abstract in the "Title and abstract" stage, the date was accepted in only one format, and the review card gave the answer together with the question. All three were fixed.
- **The public key went into the app (v0.11.2).** On December 25, 2026, no version had been published for download.
- **Everything on the same ruler (v0.11.3).** The project owner noticed boxes, fields and buttons out of line. Each screen had its own margins. The measures moved to a single place, and a test warns when a screen uses a style that does not exist.
- **The first minutes (v0.11.4 and v0.11.5).** The app was installed from scratch and used as by someone opening it for the first time. That, and not the automatic tests, brought out the worst defect: the search wrote inside the open note. Each part worked by itself; the mistake lived on the way from one screen to another. Version 0.11.5 closed the second half of the list: the app now says it has saved, and asks for three of the 24 words back on the day they are written down. Version 0.11.6 made that question survive closing the app halfway. Version 0.11.7 brought search inside the PDF reader.

## What the mistakes taught us

| What happened | What it taught |
|---|---|
| Mermaid worked in the tests and failed in the app, because the app freezes the common mold of JavaScript objects (v0.10.32) | A test does not replace opening the installed program |
| With 2,000 papers, opening the list froze the window for 15.8 s; today the longest pause on opening is 0.1 s (v0.10.34) | Test with a large vault, not only with the sample one |
| Building the index of 10,000 notes took 27 s, because saving one note reread everything; the defect showed up while a test was being prepared (v0.10.0) | Measure the cost of saving, not only of searching |
| "1.500", one thousand five hundred in Portuguese, became 1.5 in a table (v0.10.34) | Numbers and dates depend on the language. The app cannot guess what was already stored wrong, and the version's notes ask people to check |
| All three models got the same two questions wrong (v0.10.6) | When everyone fails the same way, the defect is usually upstream: it was the search |
| The DOI printed in a PDF could be that of a cited paper (v0.9.5) | Data without a certain origin is a suggestion, not a fact |
| Since v0.3.1, some copies of dictated sound were only released, not erased from memory. v0.10.12 started erasing the app's own and said that the transcription engine's are still only released | State the exact limit of a privacy promise |
| "Delete forever" left copies on the server (found in v0.9.18, closed in v0.9.45) | Check the promise in every place where the data lives |

## What is still open

- **The app's license.** Today it is proprietary and only the engine is GPL-3.0. On December 25, 2026 it was decided that it stays closed while a small group of guests tests it; the choice comes back to the table after that.
- **The first publication**, the paid certificates from Microsoft and Apple, and the server on the VPS.
- **The language model on Windows** and the lock on the PDF reader on Windows and macOS.
- **The rest of phase 11**: folder views, tags, a template gallery and outside agents.

The list with comments is in [Next steps](PROXIMOS-PASSOS.en.md).
