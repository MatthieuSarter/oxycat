# CHANGELOG


## v0.4.0 (2026-12-16)

### Bug Fixes

- **catalog**: 🐛 match ignore patterns against the entry's path
  ([`6c68f96`](https://github.com/MatthieuSarter/oxycat/commit/6c68f9605de847b19d05aabf09c3c5feeb6c83c9))

- **catalog**: 🐛 stop folder totals on a corrupt parent cycle
  ([`a467c07`](https://github.com/MatthieuSarter/oxycat/commit/a467c07101eb339e9fdc06622f8205a9f34059e7))

- **deps**: 🔒️ bump url to 2.5.9 and check dependencies before commits
  ([`b18e47f`](https://github.com/MatthieuSarter/oxycat/commit/b18e47ffcfeff8838cbb86473bf9cd6edac73745))

- **folders**: 🐛 stop recentering the tree on a folder already in view
  ([`4eb3d0b`](https://github.com/MatthieuSarter/oxycat/commit/4eb3d0bfdc8402dd05c69b19e4396ba4f6763c9a))

- **gui**: 🐛 reload the folders tab when its catalog is refreshed
  ([`e876fb5`](https://github.com/MatthieuSarter/oxycat/commit/e876fb59c9d239863f53bbcec02224bd799f844b))

### Features

- **catalog**: ✨ show the total size of folders
  ([`fcb11a7`](https://github.com/MatthieuSarter/oxycat/commit/fcb11a767fb8e1c9e21569b711da6e1efca9d71a))

- **folders**: ✨ navigate the folder tree with the keyboard
  ([`58509e0`](https://github.com/MatthieuSarter/oxycat/commit/58509e003249553acae80602627c8f32e2fb4f18))

- **gui**: ✨ add a catalogs tab that compares catalogs
  ([`5bf1b46`](https://github.com/MatthieuSarter/oxycat/commit/5bf1b462c06b14694573d0eba2c527f8083111c0))

- **gui**: ✨ choose and order the columns of the tables
  ([`e748e9f`](https://github.com/MatthieuSarter/oxycat/commit/e748e9ffed4111e3c8f263684839d43aa34dd664))

- **gui**: ✨ focus the search field on its tab and on Ctrl+F
  ([`0b56fdd`](https://github.com/MatthieuSarter/oxycat/commit/0b56fddee6d614450847e0764dfe8ad8a7eacee2))

- **gui**: ✨ show each entry's share of its volume
  ([`636e595`](https://github.com/MatthieuSarter/oxycat/commit/636e595e4c62a2456198118a849ac7696b6259d2))

- **gui**: ✨ switch the share column to the parent folder and scale its bars
  ([`c49dd61`](https://github.com/MatthieuSarter/oxycat/commit/c49dd61ec29e13ede2b160057c86a8920cf956af))


## v0.3.1 (2026-11-20)

### Bug Fixes

- **deps**: 🐛 replace unmaintained chrono with jiff
  ([`17f9618`](https://github.com/MatthieuSarter/oxycat/commit/17f9618af316236c5f452efc3cb05588a99d7675))

- **search**: 🐛 focus the search field at startup
  ([`74ea291`](https://github.com/MatthieuSarter/oxycat/commit/74ea29166d641c6eb858550f5521ffc34880768c))

- **search**: 🐛 open a folder result itself on double-click
  ([`acc8237`](https://github.com/MatthieuSarter/oxycat/commit/acc82372240c044b13b7dccc6fb8d6054ca91642))


## v0.3.0 (2026-11-15)

### Features

- **search**: ✨ add a "Search within results" checkbox
  ([`6e41403`](https://github.com/MatthieuSarter/oxycat/commit/6e4140356fe492c97746fa12968855210184d60f))

- **search**: ✨ compare folders on their children names
  ([`1c09eaa`](https://github.com/MatthieuSarter/oxycat/commit/1c09eaaabaf29e739a6e0c493de221cbf4db7561))

- **search**: ✨ group identical results across volumes
  ([`d84f028`](https://github.com/MatthieuSarter/oxycat/commit/d84f028ef750214941d6978926ab667622de928f))

- **search**: ✨ support AND, OR and parentheses in the search field
  ([`b2b2ed1`](https://github.com/MatthieuSarter/oxycat/commit/b2b2ed1191855ac568512e8ac4909f5561e1298e))


## v0.2.0 (2026-11-11)

### Bug Fixes

- **catalog**: 🐛 open catalogs read-write only when their schema needs an upgrade
  ([`c269e0a`](https://github.com/MatthieuSarter/oxycat/commit/c269e0ac2995f3b7b4bbe725e70c0984672d89f8))

- **config**: 🐛 save oxycat.toml atomically
  ([`1251068`](https://github.com/MatthieuSarter/oxycat/commit/1251068aee3adbe0a6092a95d9b8c8d2784989ef))

- **core**: 🔒 refuse catalog entry names that would leave the source folder
  ([`579c846`](https://github.com/MatthieuSarter/oxycat/commit/579c84627d1added83c1b47e4ec0fc0a1af8639a))

### Features

- **gui**: ✨ log panics to a crash file and report startup and search-thread failures
  ([`0835de7`](https://github.com/MatthieuSarter/oxycat/commit/0835de78181a44e7b860576ac230b63606f92702))


## v0.1.0 (2026-11-11)

- Initial Release
