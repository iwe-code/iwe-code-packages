<?php

use BadgeKit\Badge;
use Fixture\BadgePreview;
use Fixture\LongLabel;
use Fixture\ShortLabel;
use PHPUnit\Framework\TestCase;

require_once __DIR__ . '/../vendor/autoload.php';

final class BadgePreviewTest extends TestCase
{
    public function testShortLabel(): void
    {
        $badge = new Badge('Ada');
        $preview = new BadgePreview();
        $value = $preview->render(new ShortLabel(), $badge);
        self::assertSame('Ada', $value);
    }

    public function testShortLabelExtended(): void
    {
        $preview = new BadgePreview();
        self::assertSame('Badge Ada', $preview->render(new LongLabel(), new Badge('Ada')));
    }
}
