<?php
use Fixture\UserCard;
require __DIR__ . '/vendor/autoload.php';
$card = new UserCard();
echo $card->displayName;
