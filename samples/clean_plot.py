# Clean the data and plot it.
d = read_csv("samples/data.csv")
d = d.dropna()
d["distance"] = d["distance"] * 1000  # metres to millimetres
t = d["t"].to_numpy()
y = d["distance"].to_numpy()
figure(figsize=(6, 4))
plot(t, y, "o-")
savefig("samples/plot.png")
