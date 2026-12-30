# Filter a signal with FFT and plot the result.
fs = 1000.0
t2 = arange(0, 1, 1 / fs)
signal = sin(2 * np.pi * 5 * t2) + 0.5 * randn(t2.size)
b, a = butter(4, 20 / (fs / 2))
clean = filtfilt(b, a, signal)
spec = np.abs(fft(signal))
figure(figsize=(6, 4))
plot(t2, signal, label="raw")
plot(t2, clean, label="filtered")
figure()
plot(np.fft.fftfreq(signal.size, 1 / fs), spec)
savefig("samples/fft.png")
