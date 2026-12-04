<?php
namespace Fixture;

use BadgeKit\Badge;

final class BadgePreview
{
    public function render(BadgeLabel $formatter, Badge $badge): string
    {
        return $formatter->label($badge);
    }
}
