# Recorded OpenAngel exchanges

[The OpenAngel 0.2 lunch walkthrough](lunch-paragraph/README.md) follows Bento and Tiffin as they obtain tokens, ask for permissions, and read after the person approves. It shows the browser return addresses after a yes and a no, Bento's acknowledgment and revised answer, Tiffin's share-once expiry, and Bento's revocation.

Each JSON file under [`wire/`](lunch-paragraph/wire/) holds one company exchange. The walkthrough describes the person's actions in prose. The recorder runs the personal agent over loopback HTTP with fixture credentials and a clock starting at 2026-12-01T12:00:00Z. It advances five seconds before the first reads, five more before Bento acknowledges version 1, and fifty more for Tiffin's deadline. Transport-generated date and content-length headers are omitted.

Run `make examples` from the repository root to regenerate the JSON and walkthrough. `make test` compares their bytes with a fresh recording.
