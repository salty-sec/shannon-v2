"""What the git part of tests/run.sh has an agent work on: a program for turning one unit into another."""
import sys

FACTORS = {("km", "mi"): 0.621372, ("kg", "lb"): 2.204623}


def main(value, a, b):
    value = float(value)
    answer = value * FACTORS[a, b]
    print(f"{value:g} {a} = {answer:.3f} {b}")


main(*sys.argv[1:4])
