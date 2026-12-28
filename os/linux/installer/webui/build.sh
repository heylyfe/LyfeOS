#!/usr/bin/bash
# Builds the installer's pages with our changes (lyfeos.patch), from Fedora's own
# source package. Everything it needs is in that package, so npm downloads nothing.
#   build.sh FOLDER
# https://github.com/rhinstaller/anaconda-webui, LGPL-2.1-or-later
set -euo pipefail

out=$1
here=$(dirname "$(realpath "$0")")
dnf versionlock clear
dnf -y --repo=fedora,updates install nodejs-esbuild /usr/bin/node git-core xz rpmdevtools 'dnf5-command(download)'
mkdir /tmp/webui
cd /tmp/webui
dnf download --source anaconda-webui
rpmdev-extract -q ./*.src.rpm
tar xf ./*/anaconda-webui-node-*.tar.xz
tar xf "$(ls ./*/anaconda-webui-[0-9]*.tar.xz)"
cd anaconda-webui
mv ../node_modules .
git apply "$here/lyfeos.patch"
NODE_ENV=production NODE_PATH=/usr/lib/node_modules node build.js
mv dist "$out"
