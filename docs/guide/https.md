# HTTPS

The all-in-one image serves HTTPS on port 8080 when it is given a certificate and its key. The gateway inside the image terminates TLS ([ADR-018](https://github.com/barbacane-dev/burst/blob/main/adr/018-all-in-one-default-install.md)), with Barbacane's defaults: TLS 1.3, and hybrid post-quantum key exchange for the clients that offer it.

Behind a load balancer or a reverse proxy that terminates TLS, give the image no certificate: it serves plain HTTP on port 8080, and the gateway still applies every rule.

## Mount a Certificate

Put the certificate chain and its private key, both PEM, in a directory as `tls.crt` and `tls.key` (the names a Kubernetes TLS secret uses), and mount the directory at `/etc/burst/tls`. In `docker/docker-compose.all-in-one.yaml`, uncomment the mount, which reads `docker/tls`, and publish port 443:

```yaml
  burst:
    ports:
      - "443:8080"
      - "3001:3001"
    volumes:
      - burstdata:/var/lib/burst
      - ./tls:/etc/burst/tls:ro
```

Port 8080 then answers HTTPS only. With an identity provider, register the web client's redirect URI there as `https://<your host>/callback`.

For files elsewhere in the container, set `BURST_TLS_CERT` and `BURST_TLS_KEY` to their paths. When either variable is set, or either default file exists, the image needs both files: it stops at startup with `error: HTTPS needs a certificate and its key; cannot read <file>` instead of serving plain HTTP.

## Renewal

The gateway checks the certificate and key every 60 seconds and loads them when they change, without a restart. New connections get the new certificate; established ones keep theirs. To load them at once, send the gateway `SIGHUP`:

```bash
docker compose -f docker/docker-compose.all-in-one.yaml kill -s HUP burst
```

A pair that does not load, such as a key that does not match the certificate, leaves the previous one in use, and the gateway logs `TLS configuration not reloaded`. Write the key and the certificate, then send `SIGHUP` or wait for the next check.

Mount the directory, not the two files: a renewal that replaces the files shows through a directory mount, while a file mount keeps serving the old file. An ACME client such as certbot or lego that writes the renewed files into the mounted directory needs no restart.
