import unittest
from unittest.mock import patch

from mirror import moving_samples, verify_window


def frames(active):
    frames = bytearray()
    for i in range(6):
        for y in range(90):
            for x in range(160):
                tile = 2 * (y // 45) + x // 80
                value = 220 if active(tile, i) else 0
                frames.extend((value, 0, 0))
    return frames


class MotionTest(unittest.TestCase):
    def test_motion_in_each_tile(self):
        self.assertEqual(moving_samples(frames(lambda t, i: i % 2)), [5] * 4)

    def test_static_tile(self):
        data = frames(lambda t, i: t != 2 and i % 2)
        self.assertEqual(moving_samples(data), [5, 5, 0, 5])

    def test_single_transition(self):
        self.assertEqual(moving_samples(frames(lambda t, i: i >= 3)), [1] * 4)

    def test_incomplete_capture(self):
        with self.assertRaises(RuntimeError):
            moving_samples(b'')

    @patch('mirror.win32gui')
    def test_child_surface_and_unrelated_window(self, gui):
        bounds = (1920, -97, 3840, 983)
        gui.GetWindowRect.return_value = bounds
        gui.WindowFromPoint.return_value = 22
        gui.GetAncestor.return_value = 11
        verify_window(11, bounds)
        gui.GetAncestor.return_value = 33
        with self.assertRaisesRegex(RuntimeError, 'covered'):
            verify_window(11, bounds)


if __name__ == '__main__':
    unittest.main()
