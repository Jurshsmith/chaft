# Chaft invite redemption coordinator

The coordinator orders redemption and revocation for shareable workspace invites configured to use it. It stores signed registration metadata and issued permits. Peers exchange workspace keys, access envelopes, and message history separately.

Generate a dedicated signing key and print its public key for client configuration.

```sh
umask 077
openssl rand -out coordinator.key 32
chaft-invite-redemption --key-file coordinator.key --print-public-key
```

Run the coordinator with its persistent local database.

```sh
chaft-invite-redemption --key-file coordinator.key --database redemptions.sqlite
```

The HTTP listener defaults to `127.0.0.1:8787`. For remote clients, route HTTPS through a TLS reverse proxy to the local listener. Keep one authoritative database on durable local storage. Do not run from independent database copies or restore earlier state under the same signing key. Either can allow an invitation to be redeemed twice. Keep the signing key and database available across ordinary restarts.

The service accepts signed JSON at `POST /v1/register`, `POST /v1/redeem`, and `POST /v1/revoke`. Registration fixes the issuer, capability key, use limit, and expiry. A successful redemption returns a coordinator-signed permit for the claimant's exact request. An exact retry returns the same permit across restarts. Revocation blocks new permits when the coordinator commits it. Previously issued permits remain valid.


## Configure participating Chaft devices

Use compatible builds throughout the workspace before enabling coordinated
redemption. Its new signed admission event requires an updated reader. Configure
the issuer and every participating member with the same coordinator origin and
public key.

- `CHAFT_INVITE_REDEMPTION_URL` is the coordinator's HTTPS origin. Local testing
  also accepts an HTTP origin with a loopback IP address.
- `CHAFT_INVITE_REDEMPTION_PUBLIC_KEY` is the lowercase hex public key printed
  by the service.

Chaft enables coordinated redemption for newly created Member invites in these
profiles. Issue a new shareable invite after configuring the workspace and
allowing member addresses to sync. The invite carries known signed routes
with expiry timestamps. A reachable member needs the workspace history that
precedes the invite and access to the configured service. Chaft exchanges the
recipient-encrypted access response in the app and opens the workspace
automatically. Invites issued before this setup still use their original
issuer. The issuer can revoke a coordinated invite through the same service.

An authenticated claim receives a signed denial if the invite is expired, revoked, or exhausted. Expired and revoked invites return HTTP 410. Exhausted invites return HTTP 409. Invalid proofs and temporary failures receive ordinary error responses. An exact retry of a previously issued permit still returns the original permit.

## Railway deployment

1. Use the repository root as the build context and set `RAILWAY_DOCKERFILE_PATH=/apps/chaft-invite-redemption/Dockerfile`. Attach one persistent volume at `/data`. Keep a single replica.
2. Set `RAILWAY_RUN_UID=0` so the container entrypoint can assign ownership of the volume mount to its dedicated `chaft` account. The entrypoint then drops privileges before starting the service.
3. Generate 32 random bytes as 64 lowercase hexadecimal characters and set them once as the service's secret `CHAFT_INVITE_REDEMPTION_SIGNING_SEED_HEX`. Keep the secret available for ordinary redeployments. The image only needs this value at runtime.
4. On the first deployment only, set `CHAFT_INVITE_REDEMPTION_MODE=initialize`. The initialization starts with the mounted volume, creates `redemptions.sqlite`, prints the coordinator public key and deployment ledger ID to the deployment log, and exits without serving requests. An existing database file makes initialization fail.
5. Set `CHAFT_INVITE_REDEMPTION_LEDGER_ID` to the printed ledger ID, remove the initialization mode, and enable the `/healthz` deployment healthcheck. Normal startup uses Railway's `PORT` and requires the existing ledger to match both the ID and the signing key. An uninitialized volume, changed seed, or different ledger ID prevents startup.
6. Once the deployment passes its healthcheck, use the public HTTPS origin and the printed coordinator public key to configure Chaft clients.

Use Railway's start command for initialization because the volume is available at container startup. Deployments sharing the SQLite ledger require the same volume, signing seed, and ledger ID. An old snapshot of the original ledger keeps its ID, so restoring it with the same signing seed can allow previously redeemed invites to be used again. If the ledger is lost, create a new deployment with a new signing seed and reissue links. [Railway Dockerfiles](https://docs.railway.com/builds/dockerfiles) · [Railway volumes](https://docs.railway.com/volumes) · [Railway healthchecks](https://docs.railway.com/deployments/healthchecks)

To build the image locally from the repository root:

```sh
docker build -f apps/chaft-invite-redemption/Dockerfile -t chaft-invite-redemption .
```
