#!/bin/sh
# Puts the website and its data in _site/.
set -eu
cd "$(dirname "$0")/.."
mkdir -p _site
cp -r site/index.html site/app.js site/style.css games layouts schema _site/
cargo run --quiet --locked --release -- index > _site/index.json
echo "website is in _site/"
