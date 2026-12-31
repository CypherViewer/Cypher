"""Choose a desktop Cypher installation or open an HTTPS session dashboard."""

import argparse
import ipaddress
import re
import subprocess
import sys
import webbrowser
from pathlib import Path
from urllib.parse import urlsplit


def origin(value):
    """Accept a bare HTTPS origin. Credentials and API paths never belong here."""
    if (
        not value.isascii()
        or not value.isprintable()
        or any(c in value for c in " @?#%\\")
        or value.endswith((":", ":/"))
    ):
        raise ValueError("Enter an HTTPS address without credentials or parameters.")
    parts = urlsplit(value)
    host = parts.hostname
    if parts.scheme != "https" or not host or parts.path not in ("", "/"):
        raise ValueError("Enter the HTTPS address of the dashboard, without a path.")
    if ":" in host:
        host = "[" + str(ipaddress.IPv6Address(host)) + "]"
    elif len(host) > 253 or not all(
        re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", label)
        for label in host.split(".")
    ):
        raise ValueError("Invalid dashboard host.")
    elif re.fullmatch(r"[0-9.]+", host):
        host = str(ipaddress.IPv4Address(host))
    port = parts.port
    if port == 0 or parts.netloc.lower() != host + (
        f":{port}" if port is not None else ""
    ):
        raise ValueError("Invalid host or port.")
    return f"https://{host}" + (f":{port}" if port and port != 443 else "")


def connect(mode, target):
    if mode == "remote":
        if not webbrowser.open_new_tab(origin(target) + "/"):
            raise OSError("Could not open the default browser.")
    elif mode == "local":
        viewer = Path(target).expanduser().resolve(strict=True)
        if not viewer.is_file() or (
            sys.platform == "win32" and viewer.suffix.lower() != ".exe"
        ):
            raise ValueError("Choose your installed Cypher desktop executable.")
        subprocess.Popen([str(viewer)], cwd=str(viewer.parent))
    else:
        raise ValueError("Choose local or remote.")


def choose():
    import tkinter as tk
    from tkinter import filedialog, messagebox, ttk

    root = tk.Tk()
    root.title("Cypher")
    # Mirror the desktop palette in aurora-viewer/src/theme.rs.
    style = ttk.Style(root)
    style.theme_use("clam")
    surface, ink, field = "#202A24", "#E1F3E7", "#111A14"
    raised, accent, light = "#30423A", "#32C96A", "#86F5A7"
    root.configure(background=surface)
    style.configure("TFrame", background=surface)
    style.configure("TLabel", background=surface, foreground=ink)
    style.configure(
        "TEntry", fieldbackground=field, foreground=ink, insertcolor=ink, padding=8
    )
    style.configure(
        "TButton", background=raised, foreground=ink, borderwidth=0, padding=9
    )
    style.map("TButton", background=[("active", "#126B39")])
    style.configure("Remote.TButton", background=accent, foreground=field)
    style.map("Remote.TButton", background=[("active", light)])
    frame = ttk.Frame(root, padding=20)
    frame.grid()
    ttk.Label(frame, text="Cypher Viewer", font=("TkDefaultFont", 16)).grid(
        row=0, column=0, sticky="w"
    )

    def launch(mode, target):
        if not target:
            return
        try:
            connect(mode, target)
        except (OSError, ValueError) as e:
            messagebox.showerror("Cypher", str(e), parent=root)
        else:
            root.destroy()

    def local():
        launch(
            "local",
            filedialog.askopenfilename(
                parent=root, title="Select the installed Cypher viewer"
            ),
        )

    ttk.Button(frame, text="Open local viewer...", command=local).grid(
        row=1, column=0, pady=16, sticky="ew"
    )
    ttk.Label(frame, text="Remote dashboard HTTPS address").grid(
        row=2, column=0, sticky="w"
    )
    entry = ttk.Entry(frame, width=40)
    entry.grid(row=3, column=0, pady=6, sticky="ew")
    entry.insert(0, "https://")
    entry.bind("<Return>", lambda _: launch("remote", entry.get()))
    ttk.Button(
        frame,
        text="Open remote dashboard",
        style="Remote.TButton",
        command=lambda: launch("remote", entry.get()),
    ).grid(row=4, column=0, sticky="ew")
    root.mainloop()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--local", metavar="EXECUTABLE")
    mode.add_argument("--remote", metavar="HTTPS_ORIGIN")
    args = parser.parse_args()
    try:
        if args.local is not None:
            connect("local", args.local)
        elif args.remote is not None:
            connect("remote", args.remote)
        else:
            choose()
    except (OSError, ValueError, ImportError) as error:
        parser.error(str(error))
