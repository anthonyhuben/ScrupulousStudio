# Host Scrupulous Web

Extract this archive and serve the directory containing `index.html` over HTTP or HTTPS. All application and PDF worker assets must remain together. The directory works at the site root or under a path such as `/scrupulous/`. Use the trailing slash when linking to a directory.

Serve `.wasm` as `application/wasm` and `.js` as JavaScript. Revalidate `index.html` and the unversioned PDF worker files on each deployment. Keep any existing site-wide robots rules when installing the included `robots.txt` at the server root.

For a local preview, run `python3 -m http.server 8000` in the extracted directory and open [localhost:8000](http://localhost:8000/).
