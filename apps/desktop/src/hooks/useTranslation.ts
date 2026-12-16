import { useSyncExternalStore } from 'react';
import { getAppLanguage, subscribeAppLanguage, translate } from '../services/i18n';

export function useTranslation() {
  useSyncExternalStore(subscribeAppLanguage, getAppLanguage);
  return translate;
}
