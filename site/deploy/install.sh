#!/bin/sh
# Installs, once and with sudo on the server, what publishes the site at the request of Jenkins.
set -eu
cd "$(dirname "$0")"
install -o root -g root -m 755 nexora-site-deploy /usr/local/sbin/nexora-site-deploy
install -o root -g root -m 644 nexora-site-deploy.path nexora-site-deploy.service /etc/systemd/system/
BOX=/var/lib/docker/volumes/jenkins_jenkins_home/_data/nexora-site
install -d -o root -g root -m 755 "$BOX" "$BOX/out"
install -d -o 1000 -g 1000 -m 700 "$BOX/inbox"
install -d -o root -g root -m 700 /var/lib/nexora-site-deploy
systemctl daemon-reload
systemctl enable --now nexora-site-deploy.path
echo "Installed."
