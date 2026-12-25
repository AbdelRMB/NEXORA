#!/bin/sh
# Installs on the server, with sudo, what publishes the site and the extensions at the request of Jenkins, and the
# service of the accounts. Run it again after a change of this folder or of server/publish.ts and server/dwx.ts.
set -eu
cd "$(dirname "$0")"
JENKINS=/var/lib/docker/volumes/jenkins_jenkins_home/_data
install -o root -g root -m 755 nexora-site-deploy nexora-extensions-publish /usr/local/sbin/
install -o root -g root -m 644 nexora-site-deploy.path nexora-site-deploy.service nexora-site-api.service \
  nexora-extensions-publish.path nexora-extensions-publish.service /etc/systemd/system/
for box in "$JENKINS/nexora-site" "$JENKINS/nexora-extensions"; do
  install -d -o root -g root -m 755 "$box" "$box/out"
  install -d -o 1000 -g 1000 -m 700 "$box/inbox"
done
install -d -o root -g root -m 700 /var/lib/nexora-site-deploy

# The accounts: their code, replaced at each deployment, and their data.
install -d -o root -g root -m 755 /usr/local/lib/nexora-site-api /usr/local/lib/nexora-extensions
for file in ../server/*.ts ../server/package.json; do
  case $file in *.test.ts) continue ;; esac
  install -o root -g root -m 644 "$file" /usr/local/lib/nexora-site-api/
done
install -d -o 1000 -g 1000 -m 700 /var/lib/nexora-site-api

# The signature of the extensions: code that only this script replaces, and a key made here, once.
install -o root -g root -m 644 ../server/publish.ts ../server/dwx.ts ../server/package.json /usr/local/lib/nexora-extensions/
install -d -o root -g root -m 700 /var/lib/nexora-extensions /etc/nexora
if [ ! -s /etc/nexora/extensions.key ]; then
  (umask 077 && openssl genpkey -algorithm ed25519 -out /etc/nexora/extensions.key)
  echo "New key of the extensions: put its public key in build/extensions-key.pub, then release NEXORA."
fi
echo "Public key of the extensions:"
openssl pkey -in /etc/nexora/extensions.key -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'
echo

systemctl daemon-reload
systemctl enable --now nexora-site-deploy.path nexora-extensions-publish.path
systemctl enable nexora-site-api.service
systemctl restart nexora-site-api.service
echo "Installed. In nginx, add nginx-api.conf to the server block of the site."
