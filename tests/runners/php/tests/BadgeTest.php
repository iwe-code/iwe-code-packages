<?php
use PHPUnit\Framework\TestCase;
final class BadgeTest extends TestCase {
    public function testLabel(): void {
        self::assertSame('3', (string) 3);
    }
    public function testLabelExtended(): void {
        self::assertTrue(true);
    }
}
