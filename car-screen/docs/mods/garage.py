"""The example garage in Python: python garage.py. Turn on "Garage" in Settings > Apps and mods to see its page too."""
import json, socket, time

houses = [
    {"id": 1, "name": "Ocean View", "price": 250000, "owned": True, "open": False, "x": 60, "y": 40},
    {"id": 2, "name": "Little Haiti flat", "price": 80000, "owned": False, "open": False, "x": -90, "y": 60},
]

def place(h):
    """On the map: a house that is owned lights up, and its garage has a button on the card."""
    note = ("Garage open" if h["open"] else "Garage shut") if h["owned"] else f"For sale: ${h['price']:,}"
    button = {"id": "door", "name": "Close" if h["open"] else "Open"} if h["owned"] else {"id": "buy", "name": "Buy"}
    return {"op": "place", "id": str(h["id"]), "x": h["x"], "y": h["y"], "name": h["name"], "note": note, "owned": h["owned"], "big": True, "buttons": [button]}

def run():
    with socket.create_connection(("127.0.0.1", 47818)) as s:
        send = lambda m: s.sendall((json.dumps(m) + "\n").encode())
        listing = lambda: send({"op": "tell", "data": {"houses": houses}})
        send({"hello": "Garage", "id": "example-garage", "icon": "home", "color": "#2f7d5b"})
        for h in houses:
            send(place(h))
        for line in s.makefile(encoding="utf-8"):
            m = json.loads(line)
            print(m)
            data = m.get("data") if isinstance(m.get("data"), dict) else {}
            if data.get("want") == "houses":
                listing()
            pressed = m.get("place") if m["op"] == "pressed" else data.get("id") if "do" in data else None
            for h in houses:
                if str(h["id"]) == str(pressed):
                    if h["owned"]:
                        h["open"] = not h["open"]
                    else:
                        h["owned"] = True
                    send(place(h))
                    listing()

while True:
    try:
        run()
    except OSError:
        pass  # no car screen now
    time.sleep(3)
