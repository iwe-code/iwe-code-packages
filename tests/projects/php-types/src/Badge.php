<?php
namespace Demo;
interface Named { public function caption(): string; }
interface Visible { public function visible(): bool; }
trait Displays { public function visible(): bool { return true; } }
enum Shade: string { case Light='light'; }
#[\Attribute] class Title {}
#[Title] class Badge implements Named, Visible {
    use Displays;
    public function caption(): string { return Shade::Light->value; }
}
