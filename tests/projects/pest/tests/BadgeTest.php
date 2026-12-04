<?php

describe('catalog', function () {
    it('keeps a label', function (string $label) {
        expect(strlen($label))->toBeGreaterThan(0);
    })->with([
        'short' => ['A'],
        'long.+[x]' => ['Long label'],
    ]);

    test('a nearby case', function () {
        expect(false)->toBeTrue();
    });
});
