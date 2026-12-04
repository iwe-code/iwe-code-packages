<?php

use PHPUnit\Framework\Attributes\TestWith;
use PHPUnit\Framework\TestCase;

final class UnitLabelTest extends TestCase
{
    #[TestWith(['small'], 'short')]
    #[TestWith(['large'], 'long.+[x]')]
    public function testLabel(string $label): void
    {
        self::assertNotSame('', $label);
    }

    public function testLabelExtended(): void
    {
        self::fail('A different test ran');
    }
}
