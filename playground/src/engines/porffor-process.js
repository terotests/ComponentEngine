// SPDX-License-Identifier: AGPL-3.0-or-later
// Porffor's compiler reads process.argv (its options) and process.stdout at
// module load; in a worker there is no process, so this stands in for it.
// Imported before the compiler, so it runs first.
globalThis.process ??= { argv: [], env: {}, stdout: { isTTY: false, write() {} } };
