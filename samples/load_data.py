# Load a CSV and a .mat file into variables.
import os
import numpy as np

d = read_csv("samples/data.csv")
if not os.path.exists("samples/data.mat"):
    save_mat("samples/data.mat", gain=np.array([[2.0, 0.0], [0.0, 2.0]]))
m = read_mat("samples/data.mat")
disp(d)
disp(m)
