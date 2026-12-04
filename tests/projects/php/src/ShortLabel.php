<?php
namespace Fixture;

use BadgeKit\Badge;

final class ShortLabel implements BadgeLabel
{
    public function label(Badge $badge): string
    {
        return $badge->name;
    }
}
