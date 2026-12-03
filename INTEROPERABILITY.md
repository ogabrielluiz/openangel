# OpenAngel 0.2 interoperability results

An independent AI implementer built a Go personal agent using the 0.2 specification, recorded examples and a description of the test controls. The implementer had no access to the Rust personal agent or the recipient check’s source. The Go agent used text entered by the person and had no drafting model.

Each personal agent ran with both recipients. Some steps in the recipient check use a scripted peer.

| Company agent | Rust baseline | Go first run | Go repeat with unchanged programs |
| --- | --- | --- | --- |
| Reference recipient | 71 passed | 70 passed, 1 failed | 71 passed |
| Bento | 71 passed | 69 passed, 2 test fixture errors | 71 passed |

On the first reference run, the recipient read a share-once answer after its deadline. The two Bento errors occurred when the test fixture missed its own observation window. Repeat timings support that explanation. The unchanged repeats demonstrated that a separately implemented personal agent could exchange approved answers and updates with both recipients.

The recipient check simulates consent through a test control. In a separate walk through the Go agent in Chrome, a signed-in person could see the proposed answer. Clicking **Share** returned HTTP 403. Clicking **Stop sharing** on an existing permission also returned HTTP 403. The Go agent had rejected submissions from its own pages. This browser observation applies to the tested Go build.

When checking another implementation, record both browser actions alongside the recipient-check result. A useful report identifies the program and browser versions, whether the recipient received the approved text, and what it held after its first read following revocation. Use fictional text for the walkthrough.
