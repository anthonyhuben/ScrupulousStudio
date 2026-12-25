// Library copies are stored separately from the editor's recovery document.
function openLibrary() {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open("scrupulous-library", 1);
        request.onupgradeneeded = () => {
            request.result.createObjectStore("documents");
        };
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
        request.onblocked = () => reject(new Error("Library storage is blocked by another tab."));
    });
}

export async function readLibrary() {
    const db = await openLibrary();
    try {
        return await new Promise((resolve, reject) => {
            const transaction = db.transaction("documents", "readonly");
            const store = transaction.objectStore("documents");
            const keys = store.getAllKeys();
            const values = store.getAll();
            transaction.oncomplete = () => resolve(keys.result.map((key, i) => [key, values.result[i]]));
            transaction.onerror = () => reject(transaction.error);
            transaction.onabort = () => reject(transaction.error || new Error("Library read aborted."));
        });
    } finally {
        db.close();
    }
}

export async function writeLibrary(path, bytes) {
    // Copy the WebAssembly memory before waiting for IndexedDB.
    const copy = new Uint8Array(bytes);
    const db = await openLibrary();
    try {
        await new Promise((resolve, reject) => {
            const transaction = db.transaction("documents", "readwrite");
            transaction.objectStore("documents").put(copy, path);
            transaction.oncomplete = resolve;
            transaction.onerror = () => reject(transaction.error);
            transaction.onabort = () => reject(transaction.error || new Error("Library write aborted."));
        });
    } finally {
        db.close();
    }
}
