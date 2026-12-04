<p><?php
use Demo\{Badge, Named, Visible, Shade};
require __DIR__ . '/vendor/autoload.php';
function render(Named&Visible $item): string { return $item->caption(); }
$badge = new Badge();
$choice = Shade::Light;
$badge->visible();
$label = render(item: $badge);
$lookup = new Lookup();
$lookup->current()->caption();
echo $lookup->badge->caption();
?></p>
