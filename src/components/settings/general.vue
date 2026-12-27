<template>
    <div>
        <el-form label-width="140px" class="settings-form">
            <el-form-item :label="t('settings.general.displayLanguage')">
                <el-select v-model="language" :placeholder="t('settings.general.displayLanguage')" >
                    <template #prefix>
                        <img :src="language === 'zh' ? '/logo/cn.svg' : '/logo/gb.svg'" class="language-flag" />
                    </template>
                    <el-option
                        v-for="lang in languages"
                        :key="lang.value"
                        :label="lang.label"
                        :value="lang.value"
                    >
                        <span class="flex items-center gap-2">
                            <img :src="lang.value === 'zh' ? '/logo/cn.svg' : '/logo/gb.svg'" class="language-flag" />
                            {{ lang.label }}
                        </span>
                    </el-option>
                </el-select>
            </el-form-item>

            <el-form-item :label="t('settings.general.windowPosition')">
                <el-select v-model="windowPosition" :placeholder="t('settings.general.windowPosition')">
                    <el-option
                        v-for="pos in windowPositions"
                        :key="pos.value"
                        :label="t(pos.label)"
                        :value="pos.value"
                    />
                </el-select>
            </el-form-item>

            <template v-if="isConfigLoaded">
                <el-form-item :label="t('settings.general.rememberSize')">
                    <el-switch v-model="rememberSize" />
                </el-form-item>

                <!-- <el-form-item :label="t('settings.general.alwaysOnTop')">
                    <el-switch v-model="alwaysOnTop" />
                </el-form-item> -->
            </template>
        </el-form>
    </div>
</template>

<script setup lang="ts">
import { inject } from 'vue'
import { useI18n } from 'vue-i18n'
import { preferencesKey } from '../../composables/usePreferences'

const { t } = useI18n()
const { language, windowPosition, rememberSize, isConfigLoaded } = inject(preferencesKey)!

const languages = [
  { value: 'zh', label: '中文' },
  { value: 'en', label: 'English' }
]

const windowPositions = [
  { value: 'followMouse', label: 'settings.general.followMouse' },
  { value: 'center', label: 'settings.general.center' },
  { value: 'remember', label: 'settings.general.remember' }
]
</script>

<style scoped>
.settings-form {
    max-width: 600px;
    margin: 20px auto;
    font-size: 14px;
}

.el-form-item {
    margin-bottom: 20px;
}

.el-form-item :deep(.el-form-item__content) {
    justify-content: flex-end;
    display: flex;
}

/* 添加以下样式以确保标签不会换行 */
.el-form-item :deep(.el-form-item__label) {
    white-space: nowrap;
    min-width: 180px;
}

/* 确保内容区域有足够的空间 */
.el-form-item :deep(.el-form-item__content) {
    flex: 1;
    min-width: 200px;
}

/* 确保下拉菜单和开关的字体也相应缩小 */
.settings-form :deep(.el-select),
.settings-form :deep(.el-switch) {
    font-size: 14px;
}


:deep(.el-select-dropdown__item) {
    padding: 0 20px;
}

/* 添加语言图标样式 */
.language-flag {
    width: 20px;
    height: 15px;
    object-fit: contain;
}
</style>