chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "takhrij-verify-selection",
      title: "Verify with takhrij (Ayet / Dua / Hadis)",
      contexts: ["selection"],
    });
  });
});

chrome.contextMenus.onClicked.addListener(async (info) => {
  if (info.menuItemId === "takhrij-verify-selection" && info.selectionText) {
    const key = `pending_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    await chrome.storage.local.set({ [key]: info.selectionText });
    chrome.windows.create({
      url: chrome.runtime.getURL(`popup.html?pending=${encodeURIComponent(key)}`),
      type: "popup",
      width: 460,
      height: 620,
    });
  }
});
