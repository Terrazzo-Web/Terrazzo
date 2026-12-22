// Rust owns the live content and moves its sticky app nodes between parents.
// JavaScript only measures and opens the preview's top-layer container.
let active;

export function hidePreview() {
    if (!active) return;
    const { host, dismiss } = active;
    active = undefined;
    if (host?.matches(':popover-open')) host.hidePopover();
    dismiss();
}

export function showPreview(title, id, dismiss) {
    active = { title, dismiss };
    const host = document.getElementById(id);
    if (!title.isConnected || !title.matches(':hover') || !host) {
        hidePreview();
        return;
    }
    active.host = host;
    const heading = title.closest('li');
    const tabs = heading.parentElement.parentElement.parentElement;
    const area = tabs.children[1].getBoundingClientRect();
    const anchor = heading.getBoundingClientRect();
    const left = Math.max(4, Math.min(anchor.left, innerWidth - area.width / 2 - 4));
    const top = Math.max(4, Math.min(anchor.bottom + 6, innerHeight - area.height / 2 - 4));
    host.style.width = `${area.width}px`;
    host.style.height = `${area.height}px`;
    host.style.left = `${left}px`;
    host.style.top = `${top}px`;
    host.showPopover();
}

window.addEventListener('resize', hidePreview);
window.addEventListener('scroll', (event) => {
    if (!active?.host?.contains(event.target)) hidePreview();
}, true);
window.addEventListener('dragstart', hidePreview, true);
window.addEventListener('keydown', hidePreview);
