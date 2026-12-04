<?php

function total(string $value): int
{
    if (is_numeric($value)) {
        return (int) $value;
    }
    return 0;
}
