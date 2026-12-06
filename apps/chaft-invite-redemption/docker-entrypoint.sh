#!/bin/sh
set -eu
umask 077

if ! mountpoint -q /data; then
    echo "Mount the persistent coordinator volume at /data." >&2
    exit 1
fi

if [ "$(id -u)" -eq 0 ]; then
    chown chaft:chaft /data
    chmod 0700 /data
    exec gosu chaft "$0"
fi

case "${CHAFT_INVITE_REDEMPTION_MODE:-serve}" in
    initialize)
        exec chaft-invite-redemption --key-from-env --database /data/redemptions.sqlite \
            --initialize-database
        ;;
    serve)
        exec chaft-invite-redemption --key-from-env --database /data/redemptions.sqlite \
            --require-ledger-id --bind "0.0.0.0:${PORT:-8787}"
        ;;
    *)
        echo "Set CHAFT_INVITE_REDEMPTION_MODE to serve or initialize." >&2
        exit 1
        ;;
esac
