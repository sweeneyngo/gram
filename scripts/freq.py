import sys
from wordfreq import zipf_frequency

for line in open(sys.argv[1]):
    w = line.strip()
    if w:
        print(f"{w}\t{zipf_frequency(w, 'en'):.2f}")
