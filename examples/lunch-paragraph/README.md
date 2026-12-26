# Lunch paragraph over OpenAngel 0.2

Bento asks about lunch and Tiffin asks about dinner. The exchanges use fixture credentials and a fixed clock.

The person registers Bento and Tiffin with fixed return addresses. The recorded agent ran on a loopback port. Each return below names it as `https://personal-agent.example`.

## 1. Bento obtains a token

The client credentials identify the company.

```http
POST /openangel/token HTTP/1.1
authorization: Basic YmVudG86b2FfY3NfQUFBQUFBQUFBQU0=
content-type: application/x-www-form-urlencoded

grant_type=client_credentials
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json
pragma: no-cache

{
  "access_token": "oa_at_AAAAAAAAAAQ",
  "expires_in": 3600,
  "token_type": "Bearer"
}
```

## 2. Tiffin obtains a token

The client credentials identify the company.

```http
POST /openangel/token HTTP/1.1
authorization: Basic dGlmZmluOm9hX2NzX0FBQUFBQUFBQUFV
content-type: application/x-www-form-urlencoded

grant_type=client_credentials
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json
pragma: no-cache

{
  "access_token": "oa_at_AAAAAAAAAAY",
  "expires_in": 3600,
  "token_type": "Bearer"
}
```

## 3. Bento asks for a lunch permission

The company receives a request handle and a deadline.

```http
POST /openangel/permissions HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
content-type: application/json

{
  "account": "ana@mail.example",
  "lastsSeconds": 2592000,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "stopWithinSeconds": 86400
}
```

```http
HTTP/1.1 201 Created
cache-control: no-store
content-type: application/json

{
  "decideBy": "2026-12-01T12:15:00Z",
  "request": "r_AAAAAAAAAAc"
}
```

## 4. Tiffin asks for a dinner permission

The proposed dinner terms allow a 60-second share and a 15-second use deadline after each read.

```http
POST /openangel/permissions HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAY
content-type: application/json

{
  "account": "ana@mail.example",
  "lastsSeconds": 60,
  "purpose": "Plan the weekly dinner menu in Tiffin",
  "question": "What should we know about your dinner tastes to plan your weekly menu?",
  "stopWithinSeconds": 15
}
```

```http
HTTP/1.1 201 Created
cache-control: no-store
content-type: application/json

{
  "decideBy": "2026-12-01T12:15:00Z",
  "request": "r_AAAAAAAAAAg"
}
```

The person approves the lunch text and chooses to keep it current. The browser goes to `https://bento.example/agent/return?iss=https%3A%2F%2Fpersonal-agent.example&request=r_AAAAAAAAAAc&permission=p_AAAAAAAAAAk`.

The person approves the dinner text and chooses to share once. The browser goes to `https://tiffin.example/agent/return?iss=https%3A%2F%2Fpersonal-agent.example&request=r_AAAAAAAAAAg&permission=p_AAAAAAAAAAo`.

## 5. Bento reads with the wrong request

The permission is unavailable with this handle.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?request=r_AAAAAAAAAAg HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 404 Not Found
cache-control: no-store
content-type: application/problem+json

{
  "detail": "Permission unavailable.",
  "status": 404,
  "title": "Not Found",
  "type": "about:blank"
}
```

## 6. Bento reads without a query

The reply is identical to the read with the wrong request.

```http
GET /openangel/permissions/p_AAAAAAAAAAk HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 404 Not Found
cache-control: no-store
content-type: application/problem+json

{
  "detail": "Permission unavailable.",
  "status": 404,
  "title": "Not Found",
  "type": "about:blank"
}
```

## 7. Bento reads version 1

Bento sends the request handle it kept in the browser session.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?request=r_AAAAAAAAAAc HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": {
    "text": "I like Thai curries and noodle soups for lunch.",
    "useBy": "2026-12-02T12:00:05Z",
    "version": 1
  },
  "askBy": null,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "status": "active"
}
```

## 8. Tiffin reads its share-once answer

The answer's use deadline comes before the permission expires.

```http
GET /openangel/permissions/p_AAAAAAAAAAo?request=r_AAAAAAAAAAg HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAY
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": {
    "text": "I prefer vegetable stews and grilled fish for dinner.",
    "useBy": "2026-12-01T12:00:20Z",
    "version": 1
  },
  "askBy": "2026-12-01T12:01:00Z",
  "purpose": "Plan the weekly dinner menu in Tiffin",
  "question": "What should we know about your dinner tastes to plan your weekly menu?",
  "status": "active"
}
```

## 9. Tiffin tries Bento's permission

The token belongs to a different company.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?request=r_AAAAAAAAAAc HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAY
```

```http
HTTP/1.1 404 Not Found
cache-control: no-store
content-type: application/problem+json

{
  "detail": "Permission unavailable.",
  "status": 404,
  "title": "Not Found",
  "type": "about:blank"
}
```

## 10. Bento reads again with received

Bento reports that it kept version 1. The read moves the use deadline forward.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?received=1 HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": {
    "text": "I like Thai curries and noodle soups for lunch.",
    "useBy": "2026-12-02T12:00:10Z",
    "version": 1
  },
  "askBy": null,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "status": "active"
}
```

The person approves new wording for Bento.

## 11. Bento reads version 2

The revised text takes effect immediately.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?received=1 HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": {
    "text": "I like Thai curries and lentil soup for lunch.",
    "useBy": "2026-12-02T12:00:10Z",
    "version": 2
  },
  "askBy": null,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "status": "active"
}
```

The person sets the lunch answer aside. The permission stays active.

## 12. Bento reads an empty answer

Bento deletes the text it held.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?received=2 HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": null,
  "askBy": null,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "status": "active"
}
```

## 13. Tiffin reads at its deadline

The permission has expired and the token still works.

```http
GET /openangel/permissions/p_AAAAAAAAAAo?received=1 HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAY
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": null,
  "askBy": "2026-12-01T12:01:00Z",
  "purpose": "Plan the weekly dinner menu in Tiffin",
  "question": "What should we know about your dinner tastes to plan your weekly menu?",
  "status": "expired"
}
```

The person revokes Bento's permission.

## 14. Bento reads the revoked permission

Bento stops reading the permission and retains no text.

```http
GET /openangel/permissions/p_AAAAAAAAAAk?received=2 HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
```

```http
HTTP/1.1 200 OK
cache-control: no-store
content-type: application/json

{
  "answer": null,
  "askBy": null,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "status": "revoked"
}
```

## 15. Bento starts another request

A new request has its own handle and deadline.

```http
POST /openangel/permissions HTTP/1.1
authorization: Bearer oa_at_AAAAAAAAAAQ
content-type: application/json

{
  "account": "ana@mail.example",
  "lastsSeconds": 2592000,
  "purpose": "Recommend weekday lunches in the Bento app",
  "question": "What should we know about your weekday lunch tastes to recommend meals?",
  "stopWithinSeconds": 86400
}
```

```http
HTTP/1.1 201 Created
cache-control: no-store
content-type: application/json

{
  "decideBy": "2026-12-01T12:16:00Z",
  "request": "r_AAAAAAAAAAs"
}
```

The person chooses not to share. The browser goes to `https://bento.example/agent/return?iss=https%3A%2F%2Fpersonal-agent.example&request=r_AAAAAAAAAAs`.
