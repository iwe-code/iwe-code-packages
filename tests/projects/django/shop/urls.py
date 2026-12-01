from django.urls import path
from .views import detail
app_name = "shop"
urlpatterns = [path("detail/", detail, name="detail")]
