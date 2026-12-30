# Fit a line to the data and draw it on the same plot.
p = np.polyfit(t, y, 1)
fit = np.polyval(p, t)
plot(t, fit, "--")
print("slope", p[0], "intercept", p[1])
