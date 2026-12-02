// better-sqlite3 ships prebuilds and `dependenciesMeta.built` is false, so this build tool
// is never invoked. The stub keeps the vulnerable node-gyp -> tar@7 tree out of the lock.
throw new Error('node-gyp is stubbed out; better-sqlite3 uses its bundled prebuild');
