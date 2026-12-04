<?php
/** @property-read \Demo\Badge $badge
 * @method \Demo\Badge current()
 */
class Lookup {
    public function __get(string $name): \Demo\Badge {
        return match ($name) {
            'badge' => new \Demo\Badge(),
            default => throw new \OutOfBoundsException($name),
        };
    }

    public function __call(string $name, array $arguments): \Demo\Badge {
        return match ($name) {
            'current' => $this->badge,
            default => throw new \BadMethodCallException($name),
        };
    }
}
