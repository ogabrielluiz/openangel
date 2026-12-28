# Proofs

These eight small programs follow rules of [the specification](../spec/openangel.md). Each program has a promise that says what a rule asks for. A compiler has proved that the program keeps its promise, for every input.

Some rules are for the personal agent, which gives out a person's answer. The others are for the company agent, which reads it. This page calls that agent the company. In the examples the person is Ana, and the company is Bento, a lunch app.

The programs are written in [Rattle](https://github.com/anthropics/rattle), a language like Rust. A function in Rattle can state a promise, and the compiler refuses the program if it has no proof of that promise. Read a program to see what a rule asks for. You can also [ask the programs about cases from your own agent](running.md#compare-an-agent-with-the-programs). For that you first have to build Rattle's compiler, which takes hours.

The specification is the authority. If a promise here says something else, the promise is wrong. Please [open an issue](https://github.com/ogabrielluiz/openangel/issues/new/choose).

## What is proved

| Program | Rule | Promise |
| --- | --- | --- |
| [line](line/src/lib.rt) | Section 3, what one line of text is | It accepts a text exactly when it is one line of at most so many characters. |
| [time](time/src/lib.rt) | Section 6, the one form of a time | It reads a text exactly when it is a time, and gives the moment that the text names. When it writes a time, the text is read as the same moment. |
| [connecting](connecting/src/lib.rt) | Section 4, "Connecting" | The company tries until a read succeeds, a 404 comes, `decideBy` has come or the company gives up. Each read carries `request` or `received`, as section 3 asks. The company never reads a permission that is over. |
| [holding](holding/src/lib.rt) | Section 4, "Holding an answer" | Once the company has looked at its clock, it holds an answer exactly when section 4 lets it use that answer. |
| [reading](reading/src/lib.rt) | Section 5, the table of rule 15 | A read gets the reply of the first row that holds, for any store and any record. |
| [keeping](keeping/src/lib.rt) | Section 5, rule 15 | The personal agent can crash in the middle of a change, and an old copy of its store can come back. If its record of what the person decided stays, and its clock doesn't go back, no read returns something that the person has changed or stopped since. |
| [changing](changing/src/lib.rt) | Section 5, rules 3 and 10 to 15 | For an agent that forgets nothing, a text that it wrote by itself may take effect exactly when these rules allow it. What the text says isn't checked. |
| [sharing](sharing/src/main.rt) | The programs for both sides together | If the company may use an answer, it read that answer less than `stopWithinSeconds` ago, and it was the person's answer then. This needs [five things](#when-a-person-stops-sharing). |

`reading`, `keeping` and `sharing` promise nothing for times hundreds of millions of years ahead, because adding `stopWithinSeconds` to them could go past 64 bits.

Each program has a folder. Start with [`line`](line/src/lib.rt), the shortest one.

- `src` has the code. The promise of a function stands after the word `ensures`.
- `specs/Lib.antt` says what the words of the promise mean, and quotes the rules.
- `lemmas` and `proofs` have the proofs. The compiler reads them, and you don't have to.

## When a person stops sharing

[`sharing`](sharing/src/main.rt) puts the programs for both sides together, for one permission. `keeping` and `reading` stand for the personal agent. `connecting`, `holding` and `line` stand for the company.

Suppose Ana shares an answer with Bento, and Bento may use it for one hour after each read. She stops at noon. When Bento looks at its clock at one o'clock, it has nothing left to use.

Ana's agent keeps her permissions and answers in its store. It also writes each thing that she decides to a record, which stays as it is when the store is restored (rule 15). The proof covers any number of these events, in any order:

- A reply to Bento gets lost.
- Ana's agent crashes after it wrote a change to its record, and the change never reaches its store.
- Ana's agent gets an old copy of its store back, for example one from before the stop.
- Bento restarts without its text, or without knowing where the permission stands.

The promise needs five things:

- Ana's agent wrote the stop to its record, as rule 15 asks.
- The record never gets lost, and it doesn't go back when the store does.
- The clock of Ana's agent doesn't go back.
- Bento's clock agrees with it. If Bento's clock is a minute behind, which is the most that section 6 allows, Bento can use the answer for a minute more.
- Bento looks at its clock before it uses the answer, as section 3 asks.

`sharing` is also a program that runs. It plays one story of Ana and Bento, and ends with 0 if Bento has nothing left to use. The story needs all eight programs. A few small cases follow for the functions that it doesn't need, because Rattle counts the promise of a function only once a proved program uses it. The compiler proved all of this for the executable too, down to the machine code. We ran the executable as well, because the proof allows that a program runs out of stack.

## How far to trust this

- **The proofs are about the programs in this folder.** The agents in this repository have no proof.
- **A promise can be wrong.** Claude, an AI model, wrote the programs, the promises and the proofs. Other AI agents compared each promise with the specification, and we corrected what they found. No person has done that yet, and we would welcome it.
- **Rattle can be wrong.** It is new. Its [threat model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md) says what you have to trust, and lists the holes that are known.

[`mistakes.py`](mistakes.py) tests whether the promises catch mistakes. It plants one mistake at a time in a copy of a program. The compiler refused all 113, each at the function with the mistake. Often that is a small function, and its own promise only says what its code does. So not every mistake tests a promise of the table above. The script also makes 15 changes that do no harm, and the compiler accepted each of them.

## The agents in this repository

We gave the same cases to the programs and to the code of this repository at commit `eea6b42`, but with the later Python SDK `0.1.0a3`. For `changing` it was commit `35e3d38`, in which the code of the personal agent is the same.

| Program | Compared with | Cases | Different |
| --- | --- | --- | --- |
| line | The 13 places that check a line, in both agents, both SDKs and the schemas | 2,273,128 texts, with every character of Unicode | 0 |
| time | What reads the times of a message in `conformance/src`, in both SDKs and in the check of the schemas | 564,408 texts | 0 |
| time | What writes a time in the personal agent and in the TypeScript SDK | 200,007 times for each | 0 |
| holding | What the reference company agent makes of a reply | 1,000,000 random histories | 0 |
| connecting | Both SDKs, in 40,000 random stories with crashes and lost replies | 377,567 | 0 |
| reading | The personal agent, over HTTP, in 300 random histories with stops and restores | 29,560 | 0 |
| keeping | The same histories, in which the store also fails to save some changes that the record has | 24,088 | 0 |
| changing | The texts that the personal agent wrote by itself, in 1,500 random histories with restores | 19,506 | 808, explained below |

These are tests, so they say nothing about a case that didn't run.

Five of the 13 places that check a line also refuse a character that a screen can leave out, as sections 3 and 5 ask. `line` doesn't check that, so such a refusal doesn't count as a difference.

Earlier runs found four mistakes, one of them in the specification. All four are corrected:

- **The personal agent answered 404 to a `received` of ten digits or more.** Section 3 says to ignore a number that is too high. [Pull request #24](https://github.com/ogabrielluiz/openangel/pull/24) corrected that. It is commit `eea6b42`.
- **The Python SDK refused the times of the year 0000.** Version `0.1.0a3` reads them.
- **With Python 3.14 or newer the Python SDK accepted `24:00:00` as a time.** Section 6 doesn't allow that, and version `0.1.0a3` refuses it.
- **Rule 10 told the personal agent to wait because of a refusal that Ana had taken back.** She refused a text, and later approved the same words for a new request. The personal agent then let another text from the same notes take effect. Draft 8 didn't allow that until what the answer may say had changed. [Proposal 0016](../proposals/0016-approving-a-refused-text-ends-the-refusal.md) changed the rule, and the agent stayed as it was.

The 808 texts of `changing` have two reasons:

- **The personal agent held back 804 texts that the rules allow.** It may do that. Most of them cite the same notes as the current text.
- **It let 4 texts take effect because it had forgotten something.** An old copy of its store had come back. Before that, Ana had typed words of her own, or a text was waiting for her. By rule 12 each new text needs her approval then. Rule 15 accepts that the store forgets this. The program `changing` doesn't forget it.

## What isn't covered

The programs leave this out:

- What happens before the company acts on the browser's return, and the check of that return
- The token, the reply 401 for a bad one, and the pause before a company repeats a read
- The deleting of copies, which section 4 also asks for
- What a text says. `changing` takes the agent's word that a text leaves out everything the person removed
- The characters that a screen can leave out, which sections 3 and 5 don't allow
- When the personal agent may ask the person about a text, and when it has to (rules 3, 10, 11, 12 and 15)
- Which older permission a new yes ends, and what carries over from it (rules 5 and 10)
- What the person sees and presses

The comparisons leave this out too:

- The two agents together. We compared each one alone.
- For `connecting`, whether and when an SDK reads again by itself.
- For `holding`, how the reference company agent looks at its clock, restarts and recovers, and that it doesn't read a permission that is over. The comparison has its own code for that.
- For `reading`, a record that lacks a change of the store, which is the first row of the table of rule 15. The personal agent here doesn't start then.
- For `keeping`, a store that fails to save a text which the personal agent wrote by itself.
- For `changing`, a sentence that the person removes after sharing, and an answer that the agent sets aside by itself. The personal agent here can't do either yet.

[Run the proofs](running.md) says how to check all of this yourself.
