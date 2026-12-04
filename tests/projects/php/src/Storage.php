<?php
namespace Fixture;

use PDO;

final class Storage
{
    public function __construct(private PDO $connection) {}

    public function driver(): string
    {
        return (string) $this->connection->getAttribute(PDO::ATTR_DRIVER_NAME);
    }
}
