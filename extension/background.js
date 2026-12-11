chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "takhrij-verify-selection",
    title: "Verify with takhrij (Ayet / Dua / Hadis)",
    contexts: ["selection"],
  });
});

chrome.contextMenus.onClicked.addListener(async (info) => {
  if (info.menuItemId === "takhrij-verify-selection" && info.selectionText) {
    await chrome.storage.local.set({ pendingText: info.selectionText });
    // Open standalone verification popup window with selected text preloaded
    chrome.windows.create({
      url: chrome.runtime.getURL("popup.html"),
      type: "popup",
      width: 460,
      height: 620,
    });
  }
});
