"""Draws numbers over the things that can be clicked (Windows). Closes by itself after 60 seconds."""
import ctypes, json, sys, tkinter

u = ctypes.windll.user32
u.SetProcessDPIAware()
left, top, width, height = (u.GetSystemMetrics(i) for i in (76, 77, 78, 79))     # all monitors together
root = tkinter.Tk()
root.overrideredirect(True)
root.geometry(f"{width}x{height}{left:+d}{top:+d}")
root.attributes("-topmost", True)
root.attributes("-transparentcolor", "#010203")
canvas = tkinter.Canvas(root, bg="#010203", highlightthickness=0)
canvas.pack(fill="both", expand=True)
for n, (x, y, w, h) in enumerate(json.loads(sys.argv[1]), 1):
    label = canvas.create_text(x - left + 2, y - top + 2, text=str(n), anchor="nw", font=("Segoe UI", -16, "bold"), fill="black")
    box = canvas.create_rectangle(canvas.bbox(label), fill="#ffd21f", outline="black")
    canvas.tag_raise(label, box)
root.update_idletasks()
window = u.GetParent(root.winfo_id())
# clicks go through it, and it never takes the focus
u.SetWindowLongW(window, -20, u.GetWindowLongW(window, -20) | 0x80000 | 0x20 | 0x08000000 | 0x80)
root.after(60000, root.destroy)
root.mainloop()
