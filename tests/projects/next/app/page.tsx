import Link from 'next/link';
export default function App() {
  return <nav>
    <Link href="/home">/home</Link>
    <Link href="/catalog/blue?size=s#details">/catalog/blue</Link>
    <Link href="/archive">/archive</Link>
    <Link href="/archive/new">/archive/new</Link>
    <Link href="/archive/report">/archive/report</Link>
    <Link href="/help">/help</Link>
    <Link href="/help/editor/navigation">/help/editor/navigation</Link>
  </nav>;
}
