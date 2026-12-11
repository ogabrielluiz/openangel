Every page and state of Bento's small app, as static HTML with no script. Bento is the made-up delivery company of the demo. The pages `implementations/bento/` serves are these, byte for byte, and its tests hold them to it.

The look is plain on purpose, and unlike the personal agent's pages (white and green with round corners, against paper, ink and orange with square ones), so a person can tell at a glance whose page they are on.

- `build.py` writes the pages and holds the menu. Every value that is data is escaped. Run it with `python3 -I -B build.py`.
- `bento.css` is the one stylesheet.

Pages:

- Lunch today: `lunch` (a dish picked from the first text), `lunch-second` (from the second text of the demo), `lunch-plain` (nothing held), `lunch-no-match` (a text is held and matches no dish).
- Recommendation settings: `settings-none`, `settings-waiting` (the person is at their agent), `settings-finishing` (the person answered and Bento is still fetching the answer), `settings-active`, `settings-unanswered` (the last check did not reach the agent), `settings-cleared` (connected, nothing shared), `settings-ran-out` (the held text reached its time and the sharing still stands), `settings-revoked`, `settings-expired` (the sharing itself ended), `settings-gone` (the agent answered that it knows no such connection, and Bento holds no text: the customer can connect again), three with a one-line notice after a return or a failed start: `settings-not-shared`, `settings-refused`, `settings-unreachable`, and two with a one-line notice after a Check now that reached no agent: `settings-ran-out-unreachable`, `settings-cleared-unreachable`.
- Hard cases: `settings-long` (the longest text the contract allows, unbroken) and `settings-markup` (a text that holds markup, shown as typed).
- When something goes wrong: `error-not-found` (no page at the address), `error-not-allowed` (the address does not take that kind of request), `error-not-accepted` (a post that came from another site, which Bento does not act on), `error-wrong-address` (a request for another host name than Bento’s own: a bare page with no account on it, because whoever asks under another name must learn nothing), and `error-failed` (Bento could not finish, for example because it could not save).

How the pick works, so the page can say why: Bento counts how many of a dish's words appear in the text it holds, treating a plural as its singular. Most matches wins, and a tie goes to the dish earlier on the menu. With no match, or no text, it shows today's pick, which is the first dish. This is a plain word match and not a recommender: it does not understand "I do not eat pork".
