# Break-glass login (optional)

If the OIDC provider is down you may still want an emergency local login. It is **off** unless
`OIDC_BREAKGLASS_HASH` is set, and then only opens when all of these hold: a hash is set, the provider is
unreachable (`OIDC_BREAKGLASS_MODE=idp-down`, default), the client address is inside `OIDC_BREAKGLASS_CIDRS`
and is not `OIDC_WAN_EDGE`, and fewer than 5 failures per address / 20 in total happened in the last 15 minutes.
Every attempt is logged (and posted to `OIDC_BREAKGLASS_ALERT_URL` if set).

Make a hash (format `scrypt:<n>:<r>:<p>:<salt b64url>:<key b64url>`):

```bash
python3 - <<'PY'
import hashlib, os, base64, getpass
b = lambda x: base64.urlsafe_b64encode(x).rstrip(b"=").decode()
pw, salt = getpass.getpass("password: ").encode(), os.urandom(16)
n, r, p = 16384, 8, 1
print("scrypt:%d:%d:%d:%s:%s" % (n, r, p, b(salt), b(hashlib.scrypt(pw, salt=salt, n=n, r=r, p=p, dklen=32, maxmem=64*1024*1024))))
PY
```

Put the output in `OIDC_BREAKGLASS_HASH`. The user name is `OIDC_BREAKGLASS_USER` (default `secours`).
