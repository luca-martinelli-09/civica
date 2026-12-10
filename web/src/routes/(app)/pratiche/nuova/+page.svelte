<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import PracticeForm from '../practice-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.practice_new()} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/pratiche'), label: m.practice_title() }}
	title={m.practice_new()}
/>
<PracticeForm types={data.types} organizations={data.organizations} entities={data.entities} />
