<?php
namespace Fixture;

use BadgeKit\Badge;

interface BadgeLabel
{
    public function label(Badge $badge): string;
}
