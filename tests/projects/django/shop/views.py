from django.shortcuts import render
from django.urls import reverse

def detail(request):
    url = reverse("shop:detail")
    return render(request, "shop/detail.html", {"url": url})
