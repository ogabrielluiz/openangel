# OpenAngel 0.2 interoperability results

## The first public draft

An independent AI implementer built a Go personal agent using the 0.2 specification, recorded examples and a description of the test controls. The implementer had no access to the Rust personal agent or the recipient check’s source. The Go agent used text entered by the person and had no drafting model.

Each personal agent ran with both recipients. Some steps in the recipient check use a scripted peer.

| Company agent | Rust baseline | Go first run | Go repeat with unchanged programs |
| --- | --- | --- | --- |
| Reference recipient | 71 passed | 70 passed, 1 failed | 71 passed |
| Bento | 71 passed | 69 passed, 2 test fixture errors | 71 passed |

On the first reference run, the recipient read a share-once answer after its deadline. The two Bento errors occurred when the test fixture missed its own observation window. Repeat timings support that explanation. The unchanged repeats demonstrated that a separately implemented personal agent could exchange approved answers and updates with both recipients.

The recipient check simulates consent through a test control. In a separate walk through the Go agent in Chrome, a signed-in person could see the proposed answer. Clicking **Share** returned HTTP 403. Clicking **Stop sharing** on an existing permission also returned HTTP 403. The Go agent had rejected submissions from its own pages. This browser observation applies to the tested Go build.

When checking another implementation, record both browser actions alongside the recipient-check result. A useful report identifies the program and browser versions, whether the recipient received the approved text, and what it held after its first read following revocation. Use fictional text for the walkthrough.

## Draft 3 browser results

The new check starts in Bento's settings and uses the normal signed-in owner pages in Chrome 158.0.8127.91. With the original Go revision (`7919dfb`), clicking Share returned 403 on both attempts. Each attempt ended at that first failure. The Stop sharing failure on this revision was observed separately in the earlier walkthrough.

Both the Rust personal agent and the corrected Go revision (`c68a2e2`) completed the browser check. Bento held the exact approved text at version 1 and the expected replacement at version 2. After the person clicked Stop sharing, the first subsequent read returned no answer and Bento cleared its held text. In Rust the owner entered a new private note and a scripted model drafted the update. In Go the owner entered the replacement text directly. The browser check runs against Bento. The separate recipient check exercises offline expiry with each recipient. [Run the Chrome check](conformance/CHROME.md) · [Recipient check coverage](conformance/README.md)

Draft 3 requires the no-referrer policy on every consent-path response, including a redirect to sign in and an error. This changes what an implementation must send if it previously applied the policy only to HTML pages. The draft clarifies framing protection for HTML error pages and the requirement that a person can submit the signed-in owner's forms. [Protocol specification](spec/openangel.md)

## Draft 3 recipient results

The candidate recipient check passed all 71 steps in each pairing: Rust with the reference recipient, Rust with Bento, corrected Go with the reference recipient, and corrected Go with Bento. These runs include offline expiry. The Chrome check above separately covers the owner's decisions.

During verification of draft 2, the Rust/Bento run passed 70 of 71 steps. Its share-once check reported that the answer was already expired. The run did not record when the check sampled it. Pausing the checker while Bento continued running reproduced that message. Draft 3 records a missed observation window as a fixture error with a nonzero exit. A recipient reporting an incorrect deadline during the window still fails.
