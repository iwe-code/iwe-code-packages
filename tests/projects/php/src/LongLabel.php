<?php
namespace Fixture;

use BadgeKit\Badge;

final class LongLabel implements BadgeLabel
{
    public function label(Badge $badge): string
    {
        return 'Badge ' . $badge->name;
    }
}
