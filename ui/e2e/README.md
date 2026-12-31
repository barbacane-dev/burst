# Browser tests

Playwright tests of the basic flows, through a running Burst install: the web client and the API behind the gateway, as people use them. CI runs them against the all-in-one image with Burst accounts (the `aio-e2e` job).

Each test fails on any API answer of 400 or more it did not declare with `expectApiError`, and on any uncaught error in the page, even when the page hides it from the person using it.

## Running them

Start an install, such as the all-in-one compose file of the quick start, and create its first admin. Then:

```bash
cd ui
E2E_BASE_URL=http://localhost:8080 \
E2E_ADMIN_USERNAME=root E2E_ADMIN_PASSWORD='the admin passphrase' \
npx playwright test
```

| Variable | Meaning |
|----------|---------|
| `E2E_BASE_URL` | The install's address; default `http://localhost:8080` |
| `E2E_ADMIN_USERNAME`, `E2E_ADMIN_PASSWORD` | An admin's Burst account |
| `E2E_BROWSER_CHANNEL` | An installed browser, such as `chrome`, instead of Playwright's Chromium (`npx playwright install chromium`) |

Each run creates its own people (alice an admin; bob, carol and dave members) named with the run's id, so runs can follow each other on one install. The gateway allows 20 sign-ins a minute from one address and a run uses about 13: leave a minute between runs.

## Writing one

- Use the fixtures in `fixtures.ts`: `signIn` opens the app as a person with the token their sign-in gives, `windowOf` opens a second person's window, and `apiAs` sets up through the API what a test is not about.
- Find elements by role and accessible name, as a screen reader would. A control a test cannot name that way is a control people using assistive technology cannot name either.
- Name channels and messages with `unique`, and change only people a test creates (`newcomer`): the run's people are shared by every test.
