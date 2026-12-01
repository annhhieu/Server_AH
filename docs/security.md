# Server_AH Security Architecture

## Reference repos / standards (applied)

| Source | What we took |
|--------|----------------|
| [OWASP REST Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/REST_Security_Cheat_Sheet.html) | HTTPS only at edge, auth on every API, no secrets in URLs |
| [OWASP Microservices Security](https://cheatsheetseries.owasp.org/cheatsheets/Microservices_Security_Cheat_Sheet.html) | Gateway TLS + service-level authZ; API/ingest bind loopback |
| [OWASP ASVS](https://owasp.org/www-project-application-security-verification-standard/) | Single auth path, rate-limit login, privileged ops need stronger control |
| [constructorfabric/gears-rust ARCHITECTURE_MANIFEST](https://github.com/constructorfabric/gears-rust/blob/main/docs/ARCHITECTURE_MANIFEST.md) | AuthN vs AuthZ separation; tenant-scoped data access |

## Auth model

1. **Bootstrap admin** (only pre-created account): username `admin`, password from `ADMIN_PASSWORD` (default `stm21f103C8T6`).
2. **Login** → issues session API key (Bearer).
3. **Create user** requires **both**:
   - Admin (or higher) session Bearer token
   - Header `X-Server-Security-Key: <SERVER_SECURITY_KEY>`
4. Key file: `data/server_security_key.txt` (mode `0600`, auto-generated if missing).

## Transport / edge

- `ah-gateway`: TLS **1.3 only**, HSTS, CSP, COOP/CORP
- `ah-api` / `ah-ingest`: listen on `127.0.0.1` only

## Operational tips

```bash
# show provisioning key (keep secret)
cat data/server_security_key.txt

# create operator (example)
curl -k -H "Authorization: Bearer $SESSION" \
  -H "X-Server-Security-Key: $(cat data/server_security_key.txt)" \
  -H 'Content-Type: application/json' \
  -d '{"email":"ops1","password":"ChangeMeNow1","display_name":"Ops","role":"operator"}' \
  https://127.0.0.1:4433/api/v1/users
```
