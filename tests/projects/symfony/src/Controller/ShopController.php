<?php

namespace App\Controller;

use App\Service\Badge;
use Symfony\Bundle\FrameworkBundle\Controller\AbstractController;
use Symfony\Component\DependencyInjection\Attribute\Autowire;
use Symfony\Component\HttpFoundation\Response;

#[\Symfony\Component\Routing\Attribute\Route(name: 'shop_')]
final class ShopController extends AbstractController
{
    #[\Symfony\Component\Routing\Attribute\Route('/offers', name: 'offers')]
    public function offers(): Response
    {
        return new Response('Offers');
    }

    public function index(#[Autowire(service: 'shop.badge')] Badge $badge): Response
    {
        return $this->render('shop/detail.html.twig', ['label' => $badge->label()]);
    }
}
