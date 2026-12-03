import Link from 'next/link';
import Image from 'next/image';
import Script from 'next/script';
import type { CatalogItem } from '@/types/catalog';

export function Resources({ item }: { item: CatalogItem }) {
  return <section>
    <Link href="/archive">{item.title}</Link>
    <Image src="/cover.png" width={240} height={120} alt={item.title} />
    <Script src="/catalog.js" strategy="afterInteractive" />
  </section>;
}
